#!/usr/bin/env bash
# CI only. Run in a disposable, full checkout. Leave both versions in one
# Pages artifact because each deployment replaces the entire previous site.
set -euo pipefail

dev=${1:?expected a tested main commit}
tag=${2:?expected the latest stable release tag}
out=${3:?expected an absolute output directory outside the checkout}
[[ "$dev" =~ ^[0-9a-f]{40}$ && "$tag" =~ ^v[0-9]+\.[0-9]+\.[0-9]+$ ]] || {
  echo "Invalid main revision or stable tag: $dev $tag" >&2
  exit 1
}
git merge-base --is-ancestor "$dev" origin/main
git merge-base --is-ancestor "refs/tags/$tag^{commit}" origin/main

commit=$(git rev-parse "refs/tags/$tag^{commit}")
[[ "${IMAGE_SHA:-}" =~ ^[a-f0-9]{64}$ ]] || { echo "Expected verified image SHA-256" >&2; exit 1; }

# A release cannot contain its own final commit and image digest. Use the
# last green install guide for both sites, updating its examples before Hugo
# builds the HTML and search index. All other guides stay revision-specific.
install_guide() {
  local guide version
  guide=$(git show "$dev:docs/install.md")
  # Match only the version named in the release link, leaving tool versions alone.
  [[ "$guide" =~ /releases/tag/(v[0-9]+[.][0-9]+[.][0-9]+) ]] || return 1
  version=${BASH_REMATCH[1]}
  sed -E \
    -e "s/--source-digest [0-9a-f]{40}/--source-digest $commit/g" \
    -e "s/@sha256:[0-9a-f]{64}/@sha256:$IMAGE_SHA/g" \
    <<< "${guide//"$version"/$tag}" > docs/install.md
}

git checkout --detach "$dev"
install_guide
bazel test --lockfile_mode=error --config=release //apps/website:dev_site_test
mkdir "$out"
cp -RL bazel-bin/apps/website/dev_site "$out/dev"

git restore -- docs/install.md
git checkout --detach "refs/tags/$tag"
if [[ ! -f apps/website/BUILD.bazel ]]; then
  # v0.9.0 predates the site. Freeze its adapter at the first main commit
  # with the custom domain. Retain the tag's Rust and models.
  scaffold=$(git log --first-parent --reverse --format=%H -S'https://rustc4.com/' \
    "$dev" -- apps/website/hugo.toml | sed -n '1p')
  test -n "$scaffold"
  git archive "$scaffold" apps/website tools/hugo bazel/hugo.MODULE.bazel \
    docs/BUILD.bazel examples/BUILD.bazel cli/BUILD.bazel apps/web/src/main.ts \
    MODULE.bazel | tar -xf -
fi
install_guide
bazel test --lockfile_mode=error --config=release --//apps/website:revision="$tag" //apps/website:site_test
test ! -e bazel-bin/apps/website/site/dev
cp -RL bazel-bin/apps/website/site/. "$out/"
grep -Fq "/blob/$tag/examples/" "$out/index.html"
grep -Fq '/blob/main/examples/' "$out/dev/index.html"

for site in "$out" "$out/dev"; do
  guide="$site/docs/install/index.html"
  grep -Fq "/releases/tag/$tag" "$guide"
  grep -Fq "rustc4-$tag-linux-x86_64.tar.gz" "$guide"
  grep -Fq -- "--source-digest $commit" "$guide"
  grep -Fq "@sha256:$IMAGE_SHA" "$guide"
  grep -Fq "rustc4-$tag-linux-x86_64.tar.gz" "$site/index.json"
done
