"""Generate previews and a portable, editable bundle from each model."""

def _model(ctx):
    out = ctx.actions.declare_directory(ctx.label.name)
    src = ctx.file.model
    bundle = ctx.actions.declare_file(ctx.label.name + ".json")
    inputs = [src] + ctx.files.assets
    # rustc4 refuses to follow symlinks for model assets. Materialize only
    # declared files, preserving their paths relative to the model.
    ctx.actions.run_shell(
        inputs = inputs,
        outputs = [out, bundle],
        tools = [ctx.executable.cli],
        arguments = [ctx.executable.cli.path, out.path, bundle.path] + [f.path for f in inputs],
        command = """
set -eu
cli=$1
views=$2
bundle=$3
model=$4
shift 3
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
for file in "$@"; do
    mkdir -p "$work/$(dirname "$file")"
    cp -L "$file" "$work/$file"
done
"$cli" export svg "$work/$model" -o "$views"
"$cli" bundle "$work/$model" -o "$bundle"
""",
        mnemonic = "WebsiteModel",
    )
    return [DefaultInfo(files = depset([out, bundle]))]

model = rule(
    implementation = _model,
    attrs = {
        "model": attr.label(allow_single_file = True, mandatory = True),
        "assets": attr.label_list(allow_files = True),
        "cli": attr.label(default = "//cli", executable = True, cfg = "exec"),
    },
)
