"""Repository policy and regression tests. These run without network access."""

import subprocess
import unittest
from pathlib import Path

import yaml

from dependencies import UNMAINTAINED, check_results, inventory, sbom


def references(node):
    if isinstance(node, list):
        for item in node:
            yield from references(item)
    elif isinstance(node, dict):
        for key, value in node.items():
            if key.lower() == "uses":
                yield value
            else:
                yield from references(value)


class Security(unittest.TestCase):
    def test_actions_pinned(self):
        files = subprocess.check_output([
            "git", "ls-files", "-z", ".github/workflows/*.yml", ".github/workflows/*.yaml",
            "action.yml", "action.yaml", "*/action.yml", "*/action.yaml",
        ]).decode().strip("\0")
        self.assertTrue(files)
        for path in files.split("\0"):
            doc = yaml.load(Path(path).read_text(), Loader=yaml.BaseLoader)
            for action in references(doc):
                if not action.startswith("./"):
                    self.assertRegex(action, r"^[^@]+@[a-fA-F0-9]{40}$", path)

    def test_sbom(self):
        packages = inventory()
        components = sbom(packages, "test", "abc")["components"]
        urls = {item["purl"] for item in components}
        self.assertEqual(len(urls), len(packages))
        for prefix in ("pkg:cargo/", "pkg:npm/"):
            self.assertTrue(any(url.startswith(prefix) for url in urls))

    def test_osv(self):
        key, notice = next(iter(UNMAINTAINED.items()))
        known = {"vulns": [{"id": notice}]}
        check_results([key, key], [known, {}])
        for results in ([], [{"next_page_token": "more"}], [{"vulns": [{"id": "NEW"}]}]):
            with self.assertRaises(ValueError):
                check_results([key], results)
        with self.assertRaises(ValueError):
            check_results([("crates.io", key[1], "other")], [known])


if __name__ == "__main__":
    unittest.main()
