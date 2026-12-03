"""What an image says of itself, given on the command line that builds it."""

def _image_label_impl(ctx):
    out = ctx.actions.declare_file(ctx.label.name + ".label")
    value = ctx.build_setting_value
    ctx.actions.write(out, "{}={}\n".format(ctx.attr.key, value) if value else "")
    return [DefaultInfo(files = depset([out]))]

image_label = rule(
    implementation = _image_label_impl,
    doc = "A flag (`--//tools/docker:<name>=<value>`) and a file holding it as `key=value`: nothing when it is not given.",
    attrs = {"key": attr.string(mandatory = True)},
    build_setting = config.string(flag = True),
)
