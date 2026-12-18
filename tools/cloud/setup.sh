#!/bin/bash
# What a Claude Code cloud session needs before it can build this repository.
# The cloud environment's setup script runs this file as root when a
# session's container is built: `bash rustc4/tools/cloud/setup.sh`.
# Nothing else runs it; on your own machine, CONTRIBUTING.md is what to follow.
set -euo pipefail

cd "$(dirname "$0")/../.."

# Bazelisk as `bazel`; it reads .bazelversion. Bazel brings Rust, LLVM and
# Node itself.
case "$(uname -m)" in
  x86_64) arch=amd64; sha=a248ae2b2b62b5baebb748f6fba7203bff1a27e5d01b55399a8406744cb539e8 ;;
  aarch64|arm64) arch=arm64; sha=b2bcc040c213b44586b121bda6d983c35df121b917c3a7a66fb16f2fa0df1a4f ;;
  *) echo "Unsupported Bazelisk architecture" >&2; exit 1 ;;
esac
binary=$(mktemp)
trap 'rm -f "$binary"' EXIT
curl -fsSL "https://github.com/bazelbuild/bazelisk/releases/download/v1.30.0/bazelisk-linux-$arch" -o "$binary"
echo "$sha  $binary" | sha256sum --check
install -m 0755 "$binary" /usr/local/bin/bazel

# A cloud session's GitHub access is to this repository alone, and the
# source archive of any other (github.com/<owner>/<repo>/archive/...) is
# refused; release downloads are not. Bazel's mirror is tried first for
# those, github.com after it. Kept in the machine's own bazelrc, so that
# nothing here changes how the repository builds anywhere else.
cat > "$HOME/.bazel_downloader.cfg" <<'EOF'
rewrite github.com/([^/]+)/([^/]+)/archive/(.+) mirror.bazel.build/github.com/$1/$2/archive/$3
rewrite github.com/([^/]+)/([^/]+)/archive/(.+) github.com/$1/$2/archive/$3
EOF
echo "common --downloader_config=$HOME/.bazel_downloader.cfg" > "$HOME/.bazelrc"

# Fetch the toolchains and build everything once, so the first test run is
# short. A failure here must not stop the session from starting.
(bazel build --keep_going //... && bazel shutdown) \
  || echo "rustc4: warm-up build failed; run 'bazel test //...' to see why"
