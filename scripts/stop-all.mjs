// Stops what your projects are running: dev servers, watchers, builds and
// tests started from a terminal in any folder beside this one, and
// switchyard's own app and engine, which outlive their terminal.
//
//   node scripts/stop-all.mjs --list    show what would stop, stop nothing
//   node scripts/stop-all.mjs           stop it
//
// Shells, editors, terminal multiplexers and agent CLIs you opened yourself
// keep running. Agents that run inside switchyard end with its engine; their
// work stays in their worktrees.

import { execFileSync } from "node:child_process";
import { basename, dirname, join, sep } from "node:path";
import { fileURLToPath } from "node:url";
import { setTimeout as sleep } from "node:timers/promises";

const root = join(dirname(fileURLToPath(import.meta.url)), "..");
const projects = dirname(root);
const listOnly = process.argv.includes("--list");
const GRACE_MS = 8000;

const OURS = new Set(["switchyard", "switchyardd", "sy-devbridge", "sy-fake-agent"]);
const SHELLS = new Set("sh bash zsh fish dash nu login tmux screen ssh mosh sudo".split(" "));
const TOOLS = new Set("less man vim nvim vi nano emacs hx claude codex gemini opencode aider cursor-agent".split(" "));

const read = (cmd, args) => {
  try {
    return execFileSync(cmd, args, { encoding: "utf8", maxBuffer: 1 << 26, stdio: ["ignore", "pipe", "ignore"] });
  } catch (e) {
    // lsof exits 1 when one of the processes is gone, and still prints the rest.
    return typeof e.stdout === "string" ? e.stdout : "";
  }
};

/** lsof writes bytes outside ASCII as `\xe2`, such as the ’ in a folder's name. */
const unescape = (path) =>
  Buffer.from(
    path.replace(/\\x([0-9a-f]{2})/g, (_, hex) => String.fromCharCode(parseInt(hex, 16))),
    /\\x[0-9a-f]{2}/.test(path) ? "latin1" : "utf8",
  ).toString("utf8");

function processes() {
  const uid = String(process.getuid());
  return read("ps", ["-axww", "-o", "pid=,ppid=,uid=,tty=,command="])
    .split("\n")
    .map((line) => /^\s*(\d+)\s+(\d+)\s+(\d+)\s+(\S+)\s+(.*)$/.exec(line))
    .filter((m) => m !== null && m[3] === uid)
    .map((m) => ({ pid: Number(m[1]), ppid: Number(m[2]), terminal: !/^\?+$/.test(m[4]), command: m[5] }));
}

function folders(pids) {
  const found = new Map();
  if (pids.length === 0) return found;
  let pid = 0;
  for (const line of read("lsof", ["-a", "-d", "cwd", "-p", pids.join(","), "-Fpn"]).split("\n")) {
    if (line.startsWith("p")) pid = Number(line.slice(1));
    else if (line.startsWith("n")) found.set(pid, unescape(line.slice(1)));
  }
  return found;
}

/** The program's own name; scripts run by node and the like count as that program's. */
function names(command) {
  const [program = "", script = ""] = command.split(/\s+/);
  return [program, script].map((part) =>
    basename(part)
      .replace(/^-/, "")
      .replace(/\.(c|m)?js$/, ""),
  );
}

function find() {
  const all = processes();
  const byPid = new Map(all.map((p) => [p.pid, p]));
  // Never this script, nor what it runs in (pnpm, the shell, the terminal).
  const self = new Set();
  for (let p = byPid.get(process.pid); p && !self.has(p.pid); p = byPid.get(p.ppid)) self.add(p.pid);

  // By the program itself, not its arguments: `vim ~/switchyard` isn't ours.
  const programs = new Map(
    read("ps", ["-axww", "-o", "pid=,comm="])
      .split("\n")
      .map((line) => /^\s*(\d+)\s+(.*)$/.exec(line))
      .filter((m) => m !== null)
      .map((m) => [Number(m[1]), basename(m[2].trim())]),
  );
  const ours = (p) => OURS.has(programs.get(p.pid));
  const kept = (p) => names(p.command).some((name) => SHELLS.has(name) || TOOLS.has(name));
  // What an agent or editor started belongs to it; what a shell started doesn't.
  const insideKept = (p) => {
    const seen = new Set();
    for (let up = byPid.get(p.ppid); up && !seen.has(up.pid); up = byPid.get(up.ppid)) {
      if (names(up.command).some((name) => TOOLS.has(name))) return true;
      seen.add(up.pid);
    }
    return false;
  };

  const candidates = all.filter((p) => !self.has(p.pid) && (ours(p) || (p.terminal && !kept(p) && !insideKept(p))));
  const cwd = folders(candidates.map((p) => p.pid));
  return candidates
    .map((p) => ({ ...p, cwd: cwd.get(p.pid) ?? "" }))
    .filter((p) => ours(p) || p.cwd.startsWith(projects + sep));
}

const signal = (pids, name) => {
  for (const pid of pids) {
    try {
      process.kill(pid, name);
    } catch {
      // It ended by itself.
    }
  }
};
const alive = (pid) => {
  try {
    process.kill(pid, 0);
    return true;
  } catch {
    return false;
  }
};

const found = find();
if (found.length === 0) {
  console.log("Nothing is running.");
  process.exit(0);
}
for (const p of found) {
  const project = p.cwd.startsWith(projects + sep) ? p.cwd.slice(projects.length + 1).split(sep)[0] : "switchyard";
  console.log(`${String(p.pid).padStart(6)}  ${project.padEnd(20)}  ${p.command.slice(0, 110)}`);
}
if (listOnly) {
  console.log(`\n${found.length} would stop. Run without --list to stop them.`);
  process.exit(0);
}

const pids = found.map((p) => p.pid);
signal(pids, "SIGTERM");
for (let waited = 0; waited < GRACE_MS && pids.some(alive); waited += 200) await sleep(200);
const stubborn = pids.filter(alive);
signal(stubborn, "SIGKILL");
await sleep(200);
const left = pids.filter(alive);
console.log(
  left.length > 0
    ? `\nStill running: ${left.join(", ")}`
    : `\nStopped ${pids.length}${stubborn.length > 0 ? ` (${stubborn.length} by force)` : ""}.`,
);
process.exit(left.length > 0 ? 1 : 0);
