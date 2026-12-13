// Writes the updater feed, latest.json (specs 0021 and 0029).
//
//   node scripts/updater-manifest.mjs <latest.json> <tag> <platform,...>=<file> [...]
//
// Each file needs its signature beside it as <file>.sig. An existing feed for
// the same version keeps its other platforms, so each release job adds its own.
// GITHUB_REPOSITORY (owner/name) says where the files are downloaded from.

import { existsSync, readFileSync, writeFileSync } from "node:fs";
import { basename, dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const root = join(dirname(fileURLToPath(import.meta.url)), "..");
const [feedPath, tag, ...entries] = process.argv.slice(2);
const repository = process.env.GITHUB_REPOSITORY;
if (!feedPath || !tag?.startsWith("v") || entries.length === 0 || !repository) {
  console.error("Usage: GITHUB_REPOSITORY=<owner/name> updater-manifest.mjs <latest.json> <tag> <platform,...>=<file>");
  process.exit(1);
}
const version = tag.slice(1);

// Minisign keys and signatures are base64 of a text whose second line is
// base64 again: 2 bytes of algorithm, then the 8 byte key id.
const keyId = (encoded) => {
  const line = Buffer.from(encoded, "base64").toString("utf8").split("\n")[1] ?? "";
  return Buffer.from(line, "base64").subarray(2, 10).toString("hex");
};
const config = JSON.parse(readFileSync(join(root, "apps/desktop/src-tauri/tauri.conf.json"), "utf8"));
const appKey = keyId(config.plugins.updater.pubkey);

const changelog = readFileSync(join(root, "CHANGELOG.md"), "utf8");
const notes = (changelog.split(/^## /m).find((s) => s.split("\n")[0].trim() === version) ?? "")
  .split("\n")
  .slice(1)
  .join("\n")
  .trim();

const old = existsSync(feedPath) ? JSON.parse(readFileSync(feedPath, "utf8")) : undefined;
const platforms = old?.version === version ? old.platforms : {};
for (const entry of entries) {
  const at = entry.indexOf("=");
  const file = entry.slice(at + 1);
  const signature = readFileSync(`${file}.sig`, "utf8").trim();
  // A release signed with another key could never be updated from: every
  // installed app would refuse what comes next.
  if (keyId(signature) !== appKey) {
    console.error(`${file} is signed with key ${keyId(signature)}, but the app trusts ${appKey} (tauri.conf.json)`);
    process.exit(1);
  }
  const url = `https://github.com/${repository}/releases/download/${tag}/${encodeURIComponent(basename(file))}`;
  for (const platform of entry.slice(0, at).split(",")) platforms[platform] = { signature, url };
}

writeFileSync(
  feedPath,
  `${JSON.stringify({ version, notes, pub_date: new Date().toISOString(), platforms }, null, 2)}\n`,
);
console.log(`${feedPath}: ${version} for ${Object.keys(platforms).join(", ")}`);
