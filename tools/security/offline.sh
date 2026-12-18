#!/usr/bin/env bash
# A disconnected container can still attempt a connection. Trace the Linux
# binary too, including all threads, and fail on any network syscall.
set -euo pipefail
binary=${1:-bazel-bin/tools/release/linux-x86_64/rustc4}
dir=$(mktemp -d)
trap 'rm -rf "$dir"' EXIT
model="$dir/model.c4"
cat > "$model" <<'MODEL'
specification { element box }
model {
    web = box 'Web' { icon https://icons.invalid/remote.svg }
    db = box 'Database' { icon ./local.svg }
}
views { view index { include * } }
MODEL
echo '<svg xmlns="http://www.w3.org/2000/svg" width="8" height="8"><circle cx="4" cy="4" r="4"/></svg>' > "$dir/local.svg"

offline() {
    strace -qq -f -e trace=%network -e signal=none -o "$dir/trace" "$binary" "$@" </dev/null
    if test -s "$dir/trace"; then
        echo "Unexpected network call from $1" >&2
        cat "$dir/trace" >&2
        exit 1
    fi
}

offline check "$model"
offline views "$model"
offline query "$model" -- overview
offline mcp "$model"
offline lsp "$model"
offline bundle "$model" -o "$dir/model.json"
offline build "$dir/model.json" -o "$dir/site"
for format in svg json png; do
    offline export "$format" "$model" -o "$dir"
    test -s "$dir/index.$format"
done
# Bundles contain the original source. Rendered diagrams must be self-contained.
for diagram in "$dir/index.svg" "$dir/index.json" "$dir/site/views/index.svg"; do
    grep -q 'data:image/svg+xml' "$diagram"
    if grep -q 'icons.invalid' "$diagram"; then
        echo "Remote icon in $diagram" >&2
        exit 1
    fi
done
