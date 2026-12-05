// How the Rust here is laid out, checked: what CLAUDE.md asks that neither
// rustc nor clippy can see. Given a folder with every Rust file of every
// crate, at its path in the repository.
//
// 1. Tests are not written in `src/`. The tests of `src/<file>.rs` are
//    `tests/<file>.rs`, which the source file names at its end.
// 2. Every file in `tests/` is the tests of the source file of its name.
// 3. No source file is longer than MAX_LINES: past that it is doing more
//    than one thing, and wants splitting the way `load/` and `graph/` were.
import assert from "node:assert/strict";
import { readdirSync, readFileSync } from "node:fs";
import { dirname, posix } from "node:path";

// The longest today is the parser. Lower this as files are split; do not
// raise it.
const MAX_LINES = 1500;

const root = process.argv[2];
const files = readdirSync(root, { recursive: true })
  .map((name) => name.split("\\").join("/"))
  .filter((name) => name.endsWith(".rs"))
  .sort();
const read = (file) => readFileSync(posix.join(root, file), "utf8");
assert.ok(files.length > 20, `expected every crate's Rust files, got ${files.length}`);

const problems = [];
const named = new Set();
for (const file of files.filter((f) => f.includes("/src/"))) {
  const text = read(file);
  const lines = text.split("\n");
  if (lines.length > MAX_LINES) {
    problems.push(`${file}: ${lines.length} lines, more than ${MAX_LINES}. Split it into a module with a file for each part.`);
  }
  const [crate, inside] = file.split("/src/");
  const wanted = `${crate}/tests/${inside}`;
  lines.forEach((line, i) => {
    const at = `${file}:${i + 1}`;
    if (/^\s*#\[(tokio::)?test\]/.test(line)) {
      problems.push(`${at}: a test in src/. Move it to ${wanted}.`);
    }
    if (/^\s*mod tests\s*\{/.test(line)) {
      problems.push(`${at}: tests written in src/. Put them in ${wanted} and name it: #[path = "…"] mod tests;`);
    }
    const path = line.match(/^\s*#\[path = "([^"]+)"\]/);
    if (path && /tests\//.test(path[1])) {
      const target = posix.normalize(posix.join(dirname(file), path[1]));
      named.add(target);
      if (target !== wanted) {
        problems.push(`${at}: names ${target} as its tests; the tests of this file are ${wanted}.`);
      }
    }
  });
}
for (const file of files.filter((f) => f.includes("/tests/"))) {
  if (!named.has(file)) {
    const [crate, inside] = file.split("/tests/");
    problems.push(`${file}: no source file names this as its tests. ${crate}/src/${inside} should, at its end.`);
  }
}

assert.deepEqual(problems, [], `\n${problems.join("\n")}\n`);
console.log(`${files.length} Rust files are laid out as they should be.`);
