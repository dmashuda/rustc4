# Install rustc4

rustc4 is a single binary. To install it, download the archive for your
platform, check the download and put `rustc4` on your `PATH`.

Releases cover Linux (x86_64 and aarch64), macOS on Apple silicon and
Windows (x86_64). On an Intel Mac, use the
[container image](#container-image) instead.

## Install a release binary

Download the archive for your platform and `SHA256SUMS` from
[the latest release](https://github.com/dmashuda/rustc4/releases/latest)
into an empty directory. The commands on this page use
[v0.10.0](https://github.com/dmashuda/rustc4/releases/tag/v0.10.0). If you
download another version, change `v0.10.0` in the file names to match.

| Platform | Archive |
| --- | --- |
| Linux x86_64 | `rustc4-v0.10.0-linux-x86_64.tar.gz` |
| Linux aarch64 | `rustc4-v0.10.0-linux-aarch64.tar.gz` |
| macOS arm64 | `rustc4-v0.10.0-macos-arm64.tar.gz` |
| Windows x86_64 | `rustc4-v0.10.0-windows-x86_64.zip` |

### Verifying a download

Check the archive before you unpack it. On Linux, run this in the
directory that holds the archive and `SHA256SUMS`.

```bash
sha256sum --check --ignore-missing SHA256SUMS
```

The output must name your archive and report `OK`.

```
rustc4-v0.10.0-linux-x86_64.tar.gz: OK
```

On macOS, run `shasum -a 256 rustc4-v0.10.0-macos-arm64.tar.gz` and compare
the result with the line for that file in `SHA256SUMS`. On Windows, do the
same with PowerShell's
`Get-FileHash .\rustc4-v0.10.0-windows-x86_64.zip -Algorithm SHA256`.
PowerShell prints the hash in capital letters, which is not a mismatch.

If the check fails, do not unpack the archive. Download both files again.

A passing check shows that the archive is the file the release lists. To
check who built it and from which source,
[verify its attestation](#check-who-built-the-archive) before you unpack
it.

### Unpack and install

On Linux x86_64, run these commands in the same directory. On Linux
aarch64 or macOS, first change the platform in the first line to
`linux-aarch64` or `macos-arm64`.

```bash
name=rustc4-v0.10.0-linux-x86_64
tar -xzf "$name.tar.gz"
mkdir -p "$HOME/.local/bin"
install -m 755 "$name/rustc4" "$HOME/.local/bin/rustc4"
"$HOME/.local/bin/rustc4" --help
```

The last command prints a summary of the commands and options. If
`rustc4 --help` on its own is not found, add `$HOME/.local/bin` to your
`PATH`.

On Windows, extract the ZIP and add the directory containing `rustc4.exe`
to your `PATH`.

```powershell
Expand-Archive .\rustc4-v0.10.0-windows-x86_64.zip -DestinationPath .\unpacked
.\unpacked\rustc4-v0.10.0-windows-x86_64\rustc4.exe --help
```

### Check who built the archive

To check who built the archive and from which source, use a current
[GitHub CLI](https://cli.github.com) signed in with `gh auth login`.
Put the name of the file you downloaded in the first line.

```bash
gh attestation verify rustc4-v0.10.0-linux-x86_64.tar.gz \
  --repo dmashuda/rustc4 \
  --signer-workflow dmashuda/rustc4/.github/workflows/release.yml \
  --source-ref refs/tags/v0.10.0 \
  --source-digest 53c34e6b724ea0c0b495eb02bbf866d6fda5018d \
  --deny-self-hosted-runners
```

The command succeeds only if this repository's release workflow built the
file from the v0.10.0 tag, at that source commit, on a runner hosted by
GitHub. For another version, change the tag and replace the digest with
that tag's commit.

### Software bill of materials (SBOM)

`SHA256SUMS` and the attestation command also cover
`rustc4-v0.10.0.cdx.json`, the CycloneDX software bill of materials
(SBOM). It lists locked Rust and npm packages and their archive hashes,
including development and editor dependencies. It does not identify which
packages are linked into each binary or cover toolchains, OS libraries or
the font in the container image.

## Container image

To run rustc4 with Docker instead of installing it, use the image
`ghcr.io/dmashuda/rustc4`, built for Linux on x86_64 and arm64. It
contains only `rustc4` and a font for PNGs. There is no shell: what
follows the image name is the `rustc4` command.

A tag can be moved to a different image, and each stable release moves
`latest`. A digest cannot change. The commands below use the digest of the
v0.10.0 image, which is the same on both architectures.

Verify the image and pull it while you are online. You need Docker and
the GitHub CLI, signed in with `gh auth login`.

```bash
image=ghcr.io/dmashuda/rustc4@sha256:9d4238e157321d7bda88a544487d2a398abdd3157c32b5c4e9ddce8b31a8ee71
gh attestation verify "oci://$image" --repo dmashuda/rustc4 \
  --signer-workflow dmashuda/rustc4/.github/workflows/release.yml \
  --source-ref refs/tags/v0.10.0 --deny-self-hosted-runners &&
  docker pull "$image"
```

### Check and export a model

In the same shell, change to a directory containing one model. These
commands mount it read-only at `/work`, where the image runs `rustc4`, and
give exports a separate writable directory. With `--pull=never` and
`--network none`, Docker uses only the image you pulled and the container
has no network. On Linux, passing your user and group IDs lets the
container read private files and write outputs you own.

```bash
user="$(id -u):$(id -g)"
docker run --rm --pull=never --network none --user "$user" \
  -v "$PWD:/work:ro" "$image" check .

mkdir -p out
docker run --rm --pull=never --network none --user "$user" \
  -v "$PWD:/work:ro" -v "$PWD/out:/out" "$image" export png . -o /out
```

The first command prints `ok:` and a count of what the model contains, or
the problems it found. The second writes one PNG for each view to `out`.

### Run the MCP server

The [MCP server](mcp.md) uses standard input and output, so this command
adds `-i`. This read-only mount supports queries. Posting review comments
needs write access beside the model, so mount it without `:ro` for a
[design review](review.md).

```bash
docker run --rm -i --pull=never --network none --user "$user" \
  -v "$PWD:/work:ro" "$image" mcp .
```

### Serve a live preview

Anyone who can reach the server can read the model without
authentication, and inside the container it listens on every interface.
Keep `127.0.0.1:` in the `-p` option so that Docker publishes the port to
your own machine only.

```bash
docker run --rm --pull=never --user "$user" -p 127.0.0.1:8080:8080 \
  -v "$PWD:/work:ro" "$image" serve .
```

Open [http://127.0.0.1:8080](http://127.0.0.1:8080) to see the model.
If port 8080 is in use, change the host mapping to
`-p 127.0.0.1:18080:8080` and open `http://127.0.0.1:18080`.

## Build from source

You can build on Linux, or on a Mac with Apple silicon and Xcode. You
cannot build on an Intel Mac or on Windows.

Install [Bazelisk](https://github.com/bazelbuild/bazelisk) as `bazel`. It
downloads the right Bazel version, and the build downloads its own Rust,
C++ and Node toolchains, so Linux needs nothing else. The first build
downloads and compiles the toolchains, which takes a while.

```bash
git clone https://github.com/dmashuda/rustc4 && cd rustc4
bazel build --config=release //cli
mkdir -p "$HOME/.local/bin"
install -m 755 bazel-bin/cli/cli "$HOME/.local/bin/rustc4"
```

Run `"$HOME/.local/bin/rustc4" --help` to check the result.

[CONTRIBUTING.md](../CONTRIBUTING.md) covers the rest: cross-compiling for
Windows and macOS, running the tests, and how the code is organised.
