// Prepares a release (spec 0021, AC-1): sets the version everywhere and
// checks the changelog has notes for it.
//
//   node scripts/release.mjs 0.2.0          set the version, check the notes
//   node scripts/release.mjs 0.2.0 --tag    also commit the change and create tag v0.2.0

import { execFileSync } from "node:child_process";
import { readFileSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const root = join(dirname(fileURLToPath(import.meta.url)), "..");
const args = process.argv.slice(2);
const version = args.find((a) => !a.startsWith("--"));
const tag = args.includes("--tag");

if (!version || !/^\d+\.\d+\.\d+(-[0-9A-Za-z.]+)?$/.test(version)) {
  console.error("Usage: pnpm release <x.y.z> [--tag]");
  process.exit(1);
}

const changelog = readFileSync(join(root, "CHANGELOG.md"), "utf8");
if (!changelog.includes(`\n## ${version}`)) {
  console.error(`CHANGELOG.md has no "## ${version}" section. Write the release notes first.`);
  process.exit(1);
}

// What the release commit holds.
const files = [
  "CHANGELOG.md",
  "package.json",
  "apps/desktop/package.json",
  "apps/desktop/src-tauri/tauri.conf.json",
  "Cargo.toml",
  "Cargo.lock",
];

if (tag) {
  // The tag must build what you tested, so nothing else may be left uncommitted.
  const status = execFileSync("git", ["status", "--porcelain", "--", ".", ...files.map((f) => `:!${f}`)], {
    cwd: root,
    encoding: "utf8",
  });
  if (status) {
    console.error(`Commit or stash these first, or the tag won't have them:\n${status}`);
    process.exit(1);
  }
}

// Replaces only the version's text, so the file keeps the layout `pnpm format:check` wants.
const setJsonVersion = (rel) => {
  const path = join(root, rel);
  const text = readFileSync(path, "utf8");
  const next = text.replace(/^( {2}"version": ")[^"]+(")/m, `$1${version}$2`);
  if (JSON.parse(next).version !== version) {
    console.error(`Could not find the version in ${rel}`);
    process.exit(1);
  }
  writeFileSync(path, next);
  console.log(`  ${rel}`);
};
setJsonVersion("package.json");
setJsonVersion("apps/desktop/package.json");
setJsonVersion("apps/desktop/src-tauri/tauri.conf.json");

const cargoPath = join(root, "Cargo.toml");
const cargo = readFileSync(cargoPath, "utf8");
const updated = cargo.replace(/(\[workspace\.package\][^[]*?\nversion = ")[^"]+(")/, `$1${version}$2`);
if (updated === cargo && !cargo.includes(`version = "${version}"`)) {
  console.error("Could not find [workspace.package] version in Cargo.toml");
  process.exit(1);
}
writeFileSync(cargoPath, updated);
console.log("  Cargo.toml");
execFileSync("cargo", ["update", "--workspace", "--offline"], { cwd: root, stdio: "inherit" });

if (tag) {
  const run = (cmd, a) => execFileSync(cmd, a, { cwd: root, stdio: "inherit" });
  run("git", ["add", ...files]);
  // Nothing to commit when the version was already set, as for the first release.
  const changed = execFileSync("git", ["diff", "--cached", "--name-only"], { cwd: root, encoding: "utf8" });
  if (changed) run("git", ["commit", "-m", `Release ${version}`]);
  run("git", ["tag", "-a", `v${version}`, "-m", `switchyard ${version}`]);
  console.log(`\nTagged v${version}. Push it to start the release build:\n  git push origin main v${version}`);
} else {
  console.log(
    `\nVersion set to ${version}. Commit it, then tag and push:\n  git tag -a v${version} -m "switchyard ${version}" && git push origin main v${version}`,
  );
}
