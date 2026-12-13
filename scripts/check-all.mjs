// Checks switchyard from end to end: every gate CI runs on macOS, in the same
// order, against the real engine. It goes on after a failure and ends with a
// summary, so one run shows everything that is wrong.
//
//   node scripts/check-all.mjs

import { spawnSync } from "node:child_process";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const root = join(dirname(fileURLToPath(import.meta.url)), "..");

// Keep in step with .github/workflows/ci.yml. The UI is built before any cargo
// step, because the app embeds apps/desktop/dist when it compiles.
const steps = [
  ["Rust format", "cargo fmt --all --check"],
  ["Format", "pnpm format:check"],
  ["Types", "pnpm typecheck"],
  ["UI build", "pnpm build"],
  ["ESLint", "pnpm lint"],
  ["Clippy", "cargo clippy --workspace --all-targets --all-features -- -D warnings"],
  ["Dependency table", "pnpm boundaries:check"],
  ["Protocol", "pnpm protocol:check"],
  ["Licences and advisories", "cargo deny --all-features check"],
  ["Rust tests", "cargo test --workspace"],
  ["Engine tests", "cargo test -p sy-daemon --features devtools"],
  ["UI tests", "pnpm test"],
  ["Test browser", "pnpm --filter @switchyard/desktop exec playwright install webkit"],
  ["End to end", "pnpm test:e2e"],
];

const results = steps.map(([name, command]) => {
  console.log(`\n━━ ${name}: ${command}`);
  const started = Date.now();
  const [program, ...args] = command.split(" ");
  const { status } = spawnSync(program, args, { cwd: root, stdio: "inherit" });
  return { name, command, ok: status === 0, seconds: Math.round((Date.now() - started) / 1000) };
});

console.log("\n");
for (const r of results) console.log(`${r.ok ? "PASS" : "FAIL"}  ${r.name.padEnd(24)} ${r.seconds}s`);
const failed = results.filter((r) => !r.ok);
console.log(
  failed.length === 0
    ? "\nEverything passed."
    : `\n${failed.length} failed. Run one again:\n${failed.map((r) => `  ${r.command}`).join("\n")}`,
);
process.exit(failed.length === 0 ? 0 : 1);
