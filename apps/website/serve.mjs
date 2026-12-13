// Serves the website while you work on it, and rebuilds it when a file changes.
//
//   node serve.mjs [port]

import { existsSync, readFileSync, statSync, watch } from "node:fs";
import { createServer } from "node:http";
import { dirname, extname, join, normalize } from "node:path";
import { fileURLToPath } from "node:url";

const here = dirname(fileURLToPath(import.meta.url));
const out = join(here, "dist");
const port = Number(process.argv[2] ?? 4321);
// site.mjs reads the address when it loads, so it has to be set first.
process.env.SITE_URL ??= `http://localhost:${port}`;
const { build } = await import("./build.mjs");
const types = {
  ".html": "text/html; charset=utf-8",
  ".css": "text/css",
  ".js": "text/javascript",
  ".json": "application/json",
  ".webp": "image/webp",
  ".png": "image/png",
  ".woff2": "font/woff2",
  ".mp4": "video/mp4",
};

const run = () => {
  try {
    const { pages, problems } = build(out);
    console.log(problems.length > 0 ? problems.join("\n") : `Built ${pages} pages`);
  } catch (error) {
    console.error(error.message);
  }
};
run();
let timer;
for (const dir of [join(here, "pages"), join(here, "public"), join(here, "../../docs")]) {
  watch(dir, { recursive: true }, () => {
    clearTimeout(timer);
    timer = setTimeout(run, 150);
  });
}

createServer((req, res) => {
  const path = normalize(decodeURIComponent(new URL(req.url, "http://localhost").pathname));
  let file = join(out, path);
  if (existsSync(file) && statSync(file).isDirectory()) file = join(file, "index.html");
  const found = file.startsWith(out) && existsSync(file);
  if (!found) file = join(out, "404.html");
  const body = readFileSync(file);
  // Browsers ask for parts of a video; Safari won't play one without this.
  const range = found && /^bytes=(\d+)-(\d*)$/.exec(req.headers.range ?? "");
  const head = { "content-type": types[extname(file)] ?? "application/octet-stream", "accept-ranges": "bytes" };
  if (range) {
    const start = Number(range[1]);
    const end = range[2] ? Number(range[2]) : body.length - 1;
    res.writeHead(206, { ...head, "content-range": `bytes ${start}-${end}/${body.length}` });
    res.end(body.subarray(start, end + 1));
    return;
  }
  res.writeHead(found ? 200 : 404, head);
  res.end(body);
}).listen(port, "127.0.0.1", () => {
  console.log(`http://localhost:${port}`);
});
