"""One inventory for OSV and the release SBOM. Run from the repository root."""

import base64
import json
import re
import subprocess
import sys
from pathlib import Path
from urllib.parse import quote

import yaml


def inventory():
    """Read the exact archives Bazel resolved, including transitive packages."""
    lock = json.loads(Path("MODULE.bazel.lock").read_text())
    extension = "@@rules_rust+//crate_universe:extensions.bzl%crate"
    repos = lock["moduleExtensions"][extension]["general"]["generatedRepoSpecs"]
    packages = {}
    for repo, spec in repos.items():
        if repo == "crates":  # The generated BUILD files for the workspace.
            continue
        attrs = spec["attributes"]
        url, = attrs["urls"]
        match = re.fullmatch(r"https://static\.crates\.io/crates/([^/]+)/([^/]+)/download", url)
        if not match or repo != "crates__" + "-".join(match.groups()):
            raise ValueError(f"unexpected crate source for {repo}")
        if not re.fullmatch("[0-9a-f]{64}", attrs["sha256"]):
            raise ValueError(f"missing SHA-256 for {repo}")
        packages["crates.io", *match.groups()] = ("SHA-256", attrs["sha256"])

    pnpm = yaml.safe_load(Path("pnpm-lock.yaml").read_text())
    if not packages or pnpm["lockfileVersion"] != "9.0" or not pnpm["packages"]:
        raise ValueError("empty inventory or unsupported lockfile")
    for key, spec in pnpm["packages"].items():
        name, version = key.rsplit("@", 1)
        algorithm, encoded = spec["resolution"]["integrity"].split("-", 1)
        digest = base64.b64decode(encoded, validate=True)
        if algorithm != "sha512" or len(digest) != 64:
            raise ValueError(f"expected SHA-512 for {key}")
        packages["npm", name, version] = ("SHA-512", digest.hex())
    return packages


def sbom(packages, release, commit):
    components = []
    for (ecosystem, name, version), (algorithm, digest) in sorted(packages.items()):
        kind = "cargo" if ecosystem == "crates.io" else "npm"
        purl = f"pkg:{kind}/{quote(name)}@{quote(version)}"
        components.append({
            "type": "library", "name": name, "version": version,
            "bom-ref": purl, "purl": purl,
            "hashes": [{"alg": algorithm, "content": digest}],
        })
    return {
        "bomFormat": "CycloneDX", "specVersion": "1.5", "version": 1,
        "metadata": {"component": {
            "type": "application", "name": "rustc4", "version": release,
            "properties": [{"name": "rustc4:commit", "value": commit}],
        }},
        "components": components,
    }


# Informational RustSec notices for resvg's font dependencies. Keep these
# visible until we can migrate. Other advisories for either package block CI.
UNMAINTAINED = {
    ("crates.io", "ttf-parser", "0.25.1"): "RUSTSEC-2026-0192",
    ("crates.io", "rustybuzz", "0.20.1"): "RUSTSEC-2026-0206",
}


def check_results(packages, results):
    failures = []
    for key, result in zip(packages, results, strict=True):
        if not isinstance(result, dict) or result.keys() - {"vulns"}:
            raise ValueError(f"incomplete OSV result for {key}")
        for advisory in result.get("vulns", []):
            if key not in UNMAINTAINED or advisory["id"] != UNMAINTAINED[key]:
                failures.append(f"{' '.join(key)} {advisory['id']}")
    if failures:
        raise ValueError("OSV advisories found\n" + "\n".join(failures))


def audit(packages):
    queries = []
    for key in packages:
        ecosystem, name, version = key
        if key in UNMAINTAINED:
            print(f"::warning::{name} {version} is unmaintained ({UNMAINTAINED[key]})")
        queries.append({"package": {"ecosystem": ecosystem, "name": name}, "version": version})
    response = subprocess.check_output([
        "curl", "--silent", "--show-error", "--fail", "--retry", "3", "--max-time", "30",
        "--header", "Content-Type: application/json", "--data-binary", "@-",
        "https://api.osv.dev/v1/querybatch",
    ], input=json.dumps({"queries": queries}).encode())
    check_results(packages, json.loads(response)["results"])
    print(f"Checked {len(queries)} locked packages against OSV")


if __name__ == "__main__":
    if sys.argv[1:] == ["audit"]:
        audit(inventory())
    elif len(sys.argv) == 4 and sys.argv[1] == "sbom":
        print(json.dumps(sbom(inventory(), *sys.argv[2:]), indent=2))
    else:
        sys.exit("usage: dependencies.py audit | sbom VERSION COMMIT")
