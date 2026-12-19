"""Run a pinned Hugo on a staged source tree."""

load("@bazel_skylib//rules:common_settings.bzl", "BuildSettingInfo")

_TYPE = "//tools/hugo:type"

def _toolchain(ctx):
    return [platform_common.ToolchainInfo(binary = ctx.file.binary)]

hugo_toolchain = rule(
    implementation = _toolchain,
    attrs = {"binary": attr.label(allow_single_file = True, mandatory = True)},
)

def _site(ctx):
    binary = ctx.toolchains[_TYPE].binary
    out = ctx.actions.declare_directory(ctx.label.name)
    args = [binary.path, ctx.file.src.path, out.path]
    if ctx.attr.base_url:
        args.extend(["--baseURL", ctx.attr.base_url])
    # Hugo resolves paths relative to --source. Keep all writes out of it.
    ctx.actions.run_shell(
        inputs = [ctx.file.src],
        tools = [binary],
        outputs = [out],
        arguments = args,
        env = {"HUGO_PARAMS_REVISION": ctx.attr.revision[BuildSettingInfo].value},
        command = """
set -eu
# Hugo skips symlinks in layouts. Dereference Bazel's sandbox inputs.
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
export HOME="$work"
cp -RL "$2" "$work/source"
"$1" --source "$work/source" --destination "$PWD/$3" --noBuildLock "${@:4}" \
    --cacheDir "$HOME/.cache" --minify --printPathWarnings --panicOnWarning
""",
        mnemonic = "Hugo",
        toolchain = _TYPE,
    )
    return [DefaultInfo(files = depset([out]))]

hugo_site = rule(
    implementation = _site,
    attrs = {
        "src": attr.label(allow_single_file = True, mandatory = True),
        "base_url": attr.string(),
        "revision": attr.label(mandatory = True, providers = [BuildSettingInfo]),
    },
    toolchains = [_TYPE],
)
