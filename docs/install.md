# Installing rustc4

rustc4 is a single binary. You can download it, run it from a container
image, or build it from source.

## Release binaries

Each [release](https://github.com/dmashuda/rustc4/releases) has an archive
for:

| Platform | Archive |
| --- | --- |
| Linux x86_64 | `rustc4-<version>-linux-x86_64.tar.gz` |
| Linux aarch64 | `rustc4-<version>-linux-aarch64.tar.gz` |
| macOS arm64 | `rustc4-<version>-macos-arm64.tar.gz` |
| Windows x86_64 | `rustc4-<version>-windows-x86_64.zip` |

Unpack it and put the binary somewhere on your `PATH`:

```bash
tar -xzf rustc4-v0.7.0-linux-x86_64.tar.gz
cp rustc4-v0.7.0-linux-x86_64/rustc4 ~/.local/bin/
```

On Windows the archive holds `rustc4.exe`:

```powershell
Expand-Archive rustc4-v0.7.0-windows-x86_64.zip
```

The release workflow also produces `rustc4-<version>.cdx.json`, a
CycloneDX software bill of materials (SBOM). It lists locked Rust and
npm packages with their archive hashes, including development and editor
dependencies. It does not identify which packages are linked into each
binary or cover toolchains, OS libraries or the container font. Verify
it with the same checksum and attestation commands as an archive.

### Verifying a download

Every release includes a `SHA256SUMS` file. Download it next to the archive
and run:

```bash
sha256sum --check --ignore-missing SHA256SUMS
```

Each archive also has a signed build attestation. With the
[GitHub CLI](https://cli.github.com) you can confirm that an archive was
built by this repository's release workflow, and from which commit:

```bash
gh attestation verify rustc4-v0.7.0-linux-x86_64.tar.gz --repo dmashuda/rustc4
```

## Container image

Each release is also published as an image for Linux x86_64 and aarch64 at
`ghcr.io/dmashuda/rustc4`. The image contains the binary and a font for
drawing PNGs. It has no shell and no base distribution.

`rustc4` is the entry point and `/work` is the working directory, so mount
your model there and pass the command as usual:

```bash
docker run --rm --network none -v "$PWD:/work:ro" ghcr.io/dmashuda/rustc4 check .
docker run --rm --network none -v "$PWD:/work" --user "$(id -u):$(id -g)" ghcr.io/dmashuda/rustc4 export png . -o out
docker run --rm -v "$PWD:/work:ro" -p 127.0.0.1:8080:8080 ghcr.io/dmashuda/rustc4 serve .
docker run --rm -i --network none -v "$PWD:/work:ro" ghcr.io/dmashuda/rustc4 mcp .
```

Pass `--user` when a command writes files. Without it they are owned by
root.

Inside the image `serve` listens on every interface (the image sets
`RUSTC4_HOST=0.0.0.0`), so publish the port on host loopback only
with `-p 127.0.0.1:8080:8080`. Anyone who can reach the server can read
the model without authentication.

Stable releases also update `latest`. For reproducible deployments, pin the
verified image by digest (`ghcr.io/dmashuda/rustc4@sha256:…`). GitHub release
immutability does not apply to container tags. Verify the image with:

```bash
gh attestation verify oci://ghcr.io/dmashuda/rustc4:v0.7.0 --repo dmashuda/rustc4
```

## From source

The build uses Bazel. Install
[Bazelisk](https://github.com/bazelbuild/bazelisk) as `bazel`. It downloads
the right Bazel version, and the build downloads its own Rust, C++ and
Node toolchains. Linux needs nothing else. macOS also needs Xcode, for
linking, and Apple silicon: an Intel Mac cannot build this.

```bash
git clone https://github.com/dmashuda/rustc4 && cd rustc4
bazel build --config=release //cli
cp bazel-bin/cli/cli ~/.local/bin/rustc4
```

The first build downloads and compiles the toolchains, which takes a while.
Later builds are fast.

### The playground

The playground is the viewer with a source editor beside it. The diagram is
redrawn as you type. It is not part of a release. Run it from a checkout:

```bash
bazel run //apps/web:serve   # http://localhost:8080
```

[CONTRIBUTING.md](../CONTRIBUTING.md) covers the rest: cross-compiling for
Windows and macOS, running the tests, and how the code is organised.
