# Installing rustc4

rustc4 is a single binary. You can download it, run it from a container
image, or build it from source.

## Release binaries

Download the archive for your platform from
[the latest release](https://github.com/dmashuda/rustc4/releases/latest).
The examples below use [v0.10.0](https://github.com/dmashuda/rustc4/releases/tag/v0.10.0).

| Platform | Archive |
| --- | --- |
| Linux x86_64 | `rustc4-v0.10.0-linux-x86_64.tar.gz` |
| Linux aarch64 | `rustc4-v0.10.0-linux-aarch64.tar.gz` |
| macOS arm64 | `rustc4-v0.10.0-macos-arm64.tar.gz` |
| Windows x86_64 | `rustc4-v0.10.0-windows-x86_64.zip` |

### Verifying a download

GitHub marks v0.10.0 immutable. Its tag and published assets cannot be
replaced. Download `SHA256SUMS` alongside the archive in a clean directory.
On Linux, check that the output names your archive and reports `OK`.

```bash
sha256sum --check --ignore-missing SHA256SUMS
```

On macOS, compare `shasum -a 256 rustc4-v0.10.0-macos-arm64.tar.gz` with the
matching line in `SHA256SUMS`. On Windows, use PowerShell's
`Get-FileHash .\rustc4-v0.10.0-windows-x86_64.zip -Algorithm SHA256`.

To check who built the file and from which source, use a current
[GitHub CLI](https://cli.github.com) signed in with `gh auth login`.
Substitute the filename you downloaded. The command checks the
v0.10.0 tag, source commit, signing workflow and runner type.

```bash
gh attestation verify rustc4-v0.10.0-linux-x86_64.tar.gz \
  --repo dmashuda/rustc4 \
  --signer-workflow dmashuda/rustc4/.github/workflows/release.yml \
  --source-ref refs/tags/v0.10.0 \
  --source-digest 53c34e6b724ea0c0b495eb02bbf866d6fda5018d \
  --deny-self-hosted-runners
```

The same checks work for `rustc4-v0.10.0.cdx.json`, the CycloneDX software
bill of materials (SBOM). It lists locked Rust and npm packages and their
archive hashes, including development and editor dependencies. It does
not identify which packages are linked into each binary or cover
toolchains, OS libraries or the container font.

### Installing the binary

After verification, unpack the archive and put `rustc4` on your `PATH`.
For Linux x86_64, use the following commands. For Linux aarch64 or macOS,
change the platform in the first line to `linux-aarch64` or `macos-arm64`.

```bash
name=rustc4-v0.10.0-linux-x86_64
tar -xzf "$name.tar.gz"
mkdir -p "$HOME/.local/bin"
install -m 755 "$name/rustc4" "$HOME/.local/bin/rustc4"
"$HOME/.local/bin/rustc4" --help
```

On Windows, extract the ZIP and add the directory containing `rustc4.exe`
to your `PATH`.

```powershell
Expand-Archive .\rustc4-v0.10.0-windows-x86_64.zip -DestinationPath .\unpacked
.\unpacked\rustc4-v0.10.0-windows-x86_64\rustc4.exe --help
```

## Container image

The Linux image supports x86_64 and arm64. It contains `rustc4` and
Liberation Sans for PNGs, with no shell or base distribution. Stable
releases update `latest`. Container tags can move even when the GitHub
release is immutable.

The following commands use the signed v0.10.0 image index for both
architectures. Verify its digest and pull it before going offline.

```bash
image=ghcr.io/dmashuda/rustc4@sha256:9d4238e157321d7bda88a544487d2a398abdd3157c32b5c4e9ddce8b31a8ee71
gh attestation verify "oci://$image" --repo dmashuda/rustc4 \
  --signer-workflow dmashuda/rustc4/.github/workflows/release.yml \
  --source-ref refs/tags/v0.10.0 --deny-self-hosted-runners &&
  docker pull "$image"
```

In the same shell, change to a directory containing one model. The image
runs `rustc4` in `/work`. Mount the model read-only and give exports a
separate writable directory. On Linux, passing your user and group IDs
lets the container read private files and write outputs you own.

```bash
user="$(id -u):$(id -g)"
docker run --rm --pull=never --network none --user "$user" \
  -v "$PWD:/work:ro" "$image" check .

mkdir -p out
docker run --rm --pull=never --network none --user "$user" \
  -v "$PWD:/work:ro" -v "$PWD/out:/out" "$image" export png . -o /out
```

The [MCP server](mcp.md) uses standard input and output. This read-only
mount supports queries. Posting review comments needs write access
beside the model.

```bash
docker run --rm -i --pull=never --network none --user "$user" \
  -v "$PWD:/work:ro" "$image" mcp .
```

For a live preview, publish the port on host loopback and open
[http://127.0.0.1:8080](http://127.0.0.1:8080). Inside the container,
`RUSTC4_HOST=0.0.0.0` lets Docker forward connections. Anyone who can
reach the server can read the model without authentication.

```bash
docker run --rm --pull=never --user "$user" -p 127.0.0.1:8080:8080 \
  -v "$PWD:/work:ro" "$image" serve .
```

If port 8080 is in use, change the host mapping to
`-p 127.0.0.1:18080:8080` and open `http://127.0.0.1:18080`.

## From source

The build uses Bazel. Install
[Bazelisk](https://github.com/bazelbuild/bazelisk) as `bazel`. It downloads
the right Bazel version, and the build downloads its own Rust, C++ and
Node toolchains. Linux needs nothing else. macOS also needs Xcode, for
linking, and Apple silicon: an Intel Mac cannot build this.

```bash
git clone https://github.com/dmashuda/rustc4 && cd rustc4
bazel build --config=release //cli
mkdir -p "$HOME/.local/bin"
install -m 755 bazel-bin/cli/cli "$HOME/.local/bin/rustc4"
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
