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

git checkout --detach "$dev"
bazel test --lockfile_mode=error --config=release //apps/website:dev_site_test
mkdir "$out"
cp -RL bazel-bin/apps/website/dev_site "$out/dev"

git checkout --detach "refs/tags/$tag"
if [[ ! -f apps/website/BUILD.bazel ]]; then
  # v0.9.0 predates the site. Freeze its adapter at the first main commit
  # with the custom domain. Retain the tag's Rust, docs and models.
  scaffold=$(git log --first-parent --reverse --format=%H -S'https://rustc4.com/' \
    "$dev" -- apps/website/hugo.toml | sed -n '1p')
  test -n "$scaffold"
  git archive "$scaffold" apps/website tools/hugo bazel/hugo.MODULE.bazel \
    docs/BUILD.bazel examples/BUILD.bazel cli/BUILD.bazel apps/web/src/main.ts \
    MODULE.bazel | tar -xf -
fi
bazel test --lockfile_mode=error --config=release --//apps/website:revision="$tag" //apps/website:site_test
test ! -e bazel-bin/apps/website/site/dev
cp -RL bazel-bin/apps/website/site/. "$out/"
grep -Fq "/blob/$tag/examples/" "$out/index.html"
grep -Fq '/blob/main/examples/' "$out/dev/index.html"
