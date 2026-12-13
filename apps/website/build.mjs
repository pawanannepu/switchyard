// Builds the website into dist/. Plain files, no framework: pages/ holds the
// hand made pages, site.mjs lists the docs, and the repository's Markdown is
// their text. A broken link, anchor or image fails the build.
//
//   node build.mjs            build into dist/
//   node build.mjs --check    build into a temporary folder, only to check it
//
// SITE_URL sets the address it's served from. SITE_RELEASE is the release the
// download links point to: a tag, or "none" to link to the releases page while
// there is no release. Default: this repository's version.

import { createHash } from "node:crypto";
import { cpSync, existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join, posix } from "node:path";
import { fileURLToPath } from "node:url";
import { Marked } from "marked";
import { docs, repo, siteUrl } from "./site.mjs";

const here = dirname(fileURLToPath(import.meta.url));
const root = join(here, "../..");
const read = (path) => readFileSync(path, "utf8");
const released = process.env.SITE_RELEASE !== "none";
const version = (
  (released && process.env.SITE_RELEASE) ||
  JSON.parse(read(join(root, "package.json"))).version
).replace(/^v/, "");
/** Where a release's file is, by the name the release workflow gives it. */
const download = (end) =>
  released ? `${repo}/releases/download/v${version}/switchyard_${version}_${end}` : `${repo}/releases`;

const escape = (s) => s.replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;").replace(/"/g, "&quot;");
const plain = (html) =>
  html
    .replace(/<[^>]+>/g, "")
    .replace(/&quot;/g, '"')
    .replace(/&#39;/g, "'")
    .replace(/&lt;/g, "<")
    .replace(/&gt;/g, ">")
    .replace(/&amp;/g, "&");
/** A heading's id, the same one GitHub gives it, so links work in both places. */
const slugify = (text) =>
  text
    .toLowerCase()
    .replace(/[^\p{L}\p{N}\s_-]/gu, "")
    .trim()
    .replace(/\s/g, "-");

const list = docs.flatMap((g) => g.pages.map((p) => ({ ...p, group: g.group })));
const byFile = new Map(list.map((p) => [p.file, p]));
const problems = [];

/** Width and height of a WebP file, so a picture keeps its place while it loads. */
function webpSize(path) {
  const b = readFileSync(path);
  const kind = b.toString("latin1", 12, 16);
  if (kind === "VP8 ") return [b.readUInt16LE(26) & 0x3fff, b.readUInt16LE(28) & 0x3fff];
  if (kind === "VP8X") return [b.readUIntLE(24, 3) + 1, b.readUIntLE(27, 3) + 1];
  throw new Error(`${path}: save it as a lossy WebP`);
}

const ALERTS = { NOTE: "Note", TIP: "Tip", IMPORTANT: "Important", WARNING: "Warning", CAUTION: "Caution" };

/** One Markdown file as HTML, with its title, summary and headings. */
function render(page, toRoot, copy) {
  const headings = [];
  const ids = new Map();
  let title = "";
  let summary = "";
  const from = posix.dirname(page.file);

  const href = (link) => {
    if (/^(https?:|mailto:|#)/.test(link)) return link;
    const [path, hash] = link.split("#");
    const file = posix.normalize(posix.join(from, path));
    const target = byFile.get(file);
    const tail = hash ? `#${hash}` : "";
    if (target) return `${toRoot}docs/${target.slug ? `${target.slug}/` : ""}${tail}`;
    if (!existsSync(join(root, file))) problems.push(`${page.file}: links to ${link}, which doesn't exist`);
    return `${repo}/${posix.extname(file) ? "blob" : "tree"}/main/${file}${tail}`;
  };

  const marked = new Marked({
    renderer: {
      heading({ tokens, depth }) {
        const html = this.parser.parseInline(tokens);
        const text = plain(html);
        if (depth === 1) {
          title = text;
          return `<h1>${html}</h1>\n`;
        }
        const base = slugify(text);
        const n = ids.get(base) ?? 0;
        ids.set(base, n + 1);
        const id = n === 0 ? base : `${base}-${n}`;
        headings.push({ id, text, depth });
        return `<h${depth} id="${id}"><a class="anchor" href="#${id}">${html}</a></h${depth}>\n`;
      },
      paragraph({ tokens }) {
        const html = this.parser.parseInline(tokens);
        if (!summary && title) {
          summary = plain(html);
          return `<p class="lead">${html}</p>\n`;
        }
        return /^<img[^>]*>$/.test(html) ? `${html}\n` : `<p>${html}</p>\n`;
      },
      link({ href: to, tokens }) {
        return `<a href="${escape(href(to))}">${this.parser.parseInline(tokens)}</a>`;
      },
      image({ href: src, text }) {
        const file = join(root, from, src);
        if (!existsSync(file)) {
          problems.push(`${page.file}: shows ${src}, which doesn't exist`);
          return "";
        }
        if (!text) problems.push(`${page.file}: ${src} has no alternative text`);
        const [w, h] = webpSize(file);
        copy(file, `docs/images/${posix.basename(src)}`);
        return `<img class="shot" src="${toRoot}docs/images/${posix.basename(src)}" width="${w}" height="${h}" loading="lazy" alt="${escape(text)}">`;
      },
      code({ text, lang }) {
        return `<div class="code"><pre tabindex="0"${lang ? ` data-lang="${escape(lang)}"` : ""}><code>${escape(text)}</code></pre><button type="button" class="copy" data-copy hidden>Copy</button></div>\n`;
      },
      table(token) {
        const cell = (c, tag) => `<${tag}>${this.parser.parseInline(c.tokens)}</${tag}>`;
        const head = token.header.map((c) =>
          c.text ? cell(c, 'th scope="col"').replace(/<\/th scope="col">$/, "</th>") : "<td></td>",
        );
        const rows = token.rows.map((r) => `<tr>${r.map((c) => cell(c, "td")).join("")}</tr>`);
        return `<div class="table" tabindex="0"><table><thead><tr>${head.join("")}</tr></thead><tbody>${rows.join("")}</tbody></table></div>\n`;
      },
      blockquote({ tokens }) {
        const html = this.parser.parse(tokens);
        const alert = /^<p[^>]*>\[!(\w+)\]\s*/.exec(html);
        const label = alert && ALERTS[alert[1]];
        if (!label) return `<blockquote>${html}</blockquote>\n`;
        const kind = label === "Warning" || label === "Caution" ? " warn" : "";
        return `<aside class="note${kind}"><p><strong>${label}</strong> ${html.slice(alert[0].length)}</aside>\n`;
      },
    },
  });
  const html = marked.parse(read(join(root, page.file)));
  if (!title) problems.push(`${page.file}: has no title`);
  return { html, title, summary, headings };
}

const mark = (cls = "") =>
  `<svg class="mark ${cls}" viewBox="0 0 100 80" width="34" height="27" aria-hidden="true"><path class="rail" d="M36.87 0H100V20H56.87ZM0 60H43.13L63.13 80H0Z"/><path class="route" d="M0 0H14.201A24 24 0 0 1 31.172 7.029L82.971 58.828A4 4 0 0 0 85.799 60H100V80H85.799A24 24 0 0 1 68.828 72.971L17.029 21.172A4 4 0 0 0 14.201 20H0Z"/></svg>`;

function shell({ title, description, path, toRoot, body, kind, hashes }) {
  const url = `${siteUrl}/${path}`;
  const here = (p) => (path.startsWith(p) ? ' aria-current="true"' : "");
  return `<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>${escape(title)}</title>
<meta name="description" content="${escape(description)}">
<meta name="theme-color" content="${kind === "home" || kind === "lost" ? "#e5161f" : "#ffffff"}">
<link rel="canonical" href="${url}">
<meta property="og:title" content="${escape(title)}">
<meta property="og:description" content="${escape(description)}">
<meta property="og:type" content="website">
<meta property="og:url" content="${url}">
<meta property="og:image" content="${siteUrl}/share.png">
<meta name="twitter:card" content="summary_large_image">
<link rel="icon" href="${toRoot}icon.png" type="image/png">
<link rel="preload" href="${toRoot}fonts/archivo.woff2" as="font" type="font/woff2" crossorigin>
<link rel="stylesheet" href="${toRoot}site.css?v=${hashes.css}">
<script src="${toRoot}site.js?v=${hashes.js}" defer></script>
</head>
<body class="${kind}" data-root="${toRoot}">
<a class="skip" href="#content">Skip to the content</a>
<header class="top">
<div class="wrap">
<a class="brand" href="${toRoot}" aria-label="switchyard, home">${mark()}<span>switchyard</span></a>
<nav aria-label="Site">
<a href="${toRoot}docs/"${path === "docs/changelog/" ? "" : here("docs/")}>Docs</a>
<a href="${toRoot}docs/changelog/"${here("docs/changelog/")}>Changelog</a>
<a href="${repo}">GitHub</a>
</nav>
<button type="button" class="find" data-search hidden>Search <kbd>/</kbd></button>
<a class="button small" href="${toRoot}download/"${here("download/")}>Download</a>
</div>
</header>
${body}
</body>
</html>
`;
}

const footer = (toRoot) => `<footer class="foot">
<div class="wrap">
<p class="brand">${mark()}<span>switchyard</span></p>
<nav aria-label="Footer">
<a href="${toRoot}download/">Download</a>
<a href="${toRoot}docs/">Docs</a>
<a href="${toRoot}docs/changelog/">Changelog</a>
<a href="${toRoot}docs/contributing/">Contributing</a>
<a href="${repo}/issues">Report a problem</a>
<a href="${repo}">Source code</a>
</nav>
<p class="fine">Free software under the <a href="${repo}/blob/main/LICENSE">Apache License 2.0</a>. The pictures are engraved from photographs Jack Delano took in Chicago's rail yards in 1942 and 1943, now in the <a href="https://www.loc.gov/pictures/collection/fsa/">Library of Congress</a>.</p>
</div>
</footer>`;

function docsPage(page, toRoot, doc) {
  const at = list.indexOf(page);
  const side = docs
    .map(
      (g) =>
        `<li><p>${g.group}</p><ul>${g.pages
          .map(
            (p) =>
              `<li><a href="${toRoot}docs/${p.slug ? `${p.slug}/` : ""}"${p.slug === page.slug ? ' aria-current="page"' : ""}>${p.nav}</a></li>`,
          )
          .join("")}</ul></li>`,
    )
    .join("");
  const step = (p, rel, label) =>
    p
      ? `<a rel="${rel}" href="${toRoot}docs/${p.slug ? `${p.slug}/` : ""}"><span>${label}</span>${p.nav}</a>`
      : "<span></span>";
  const toc = doc.headings.filter((h) => h.depth === 2);
  return `<div class="wrap docs-grid">
<details class="side" open><summary>All pages</summary><nav aria-label="Docs"><ul>${side}</ul></nav></details>
<main id="content" tabindex="-1"><article class="prose">
${doc.html}</article>
<nav class="steps" aria-label="Previous and next page">${step(list[at - 1], "prev", "Previous")}${step(list[at + 1], "next", "Next")}</nav>
<p class="edit"><a href="${repo}/edit/main/${page.file}">Edit this page on GitHub</a></p>
</main>
${toc.length > 1 ? `<aside class="toc"><nav aria-label="On this page"><p>On this page</p><ul>${toc.map((h) => `<li><a href="#${h.id}">${escape(h.text)}</a></li>`).join("")}</ul></nav></aside>` : ""}
</div>
${footer(toRoot)}`;
}

/** Every link inside the site has to land on a page, and every #anchor on an id. */
function checkLinks(pages) {
  const ids = new Map(
    [...pages].map(([p, html]) => [p, new Set([...html.matchAll(/\sid="([^"]+)"/g)].map((m) => m[1]))]),
  );
  for (const [path, html] of pages) {
    if (path === "404.html") continue;
    for (const [, kind, raw] of html.matchAll(/\s(href|src|poster)="([^"]+)"/g)) {
      if (/^(https?:|mailto:|data:)/.test(raw)) continue;
      const url = new URL(raw, `http://site/${path}`);
      const target = url.pathname.slice(1);
      const hash = decodeURIComponent(url.hash.slice(1));
      if (ids.has(target)) {
        if (hash && !ids.get(target).has(hash)) problems.push(`/${path}: ${raw} has no such heading`);
      } else if (!written.has(target)) problems.push(`/${path}: ${kind} ${raw} goes nowhere`);
    }
  }
}

const written = new Set();

export function build(out) {
  problems.length = 0;
  written.clear();
  rmSync(out, { recursive: true, force: true });
  cpSync(join(here, "public"), out, { recursive: true });
  const copy = (src, to) => {
    if (written.has(to)) return;
    written.add(to);
    mkdirSync(dirname(join(out, to)), { recursive: true });
    cpSync(src, join(out, to));
  };
  copy(join(root, "docs/media/switchyard-demo.mp4"), "media/switchyard-demo.mp4");
  copy(join(root, "apps/desktop/src-tauri/icons/128x128.png"), "icon.png");

  const hash = (f) =>
    createHash("sha256")
      .update(read(join(here, "public", f)))
      .digest("hex")
      .slice(0, 8);
  const hashes = { css: hash("site.css"), js: hash("site.js") };
  const pages = new Map();
  const write = (path, html) => {
    pages.set(path, html);
    const file = join(out, path.endsWith(".html") ? path : `${path}index.html`);
    mkdirSync(dirname(file), { recursive: true });
    writeFileSync(file, html);
  };

  // The hand made pages. The first line of each is its description.
  const fill = (name, toRoot) => {
    const [first, ...rest] = read(join(here, "pages", `${name}.html`)).split("\n");
    const meta = JSON.parse(first.replace(/^<!--|-->$/g, ""));
    const body = rest
      .join("\n")
      .replaceAll("{{root}}", toRoot)
      .replaceAll("{{repo}}", repo)
      .replaceAll("{{version}}", version)
      .replace(/\{\{file ([\w.]+)\}\}/g, (_, end) => download(end))
      .replaceAll("{{footer}}", footer(toRoot))
      .replace(/\{\{img ([\w-]+) (\w+)(?: "([^"]*)")?\}\}/g, (_, img, loading, alt = "") => {
        const [w, h] = webpSize(join(here, "public/images", `${img}.webp`));
        const small = existsSync(join(here, "public/images", `${img}-small.webp`));
        return `<img src="${toRoot}images/${img}.webp"${small ? ` srcset="${toRoot}images/${img}-small.webp 1100w, ${toRoot}images/${img}.webp ${w}w" sizes="100vw"` : ""} width="${w}" height="${h}"${loading === "lazy" ? ' loading="lazy"' : ' fetchpriority="high"'} alt="${alt}">`;
      });
    return { ...meta, body };
  };
  const base = `${new URL(siteUrl).pathname.replace(/\/$/, "")}/`;
  for (const [name, path, toRoot] of [
    ["home", "", "./"],
    ["download", "download/", "../"],
    ["lost", "404.html", base],
  ]) {
    write(path, shell({ ...fill(name, toRoot), path, toRoot, kind: name, hashes }));
  }

  const index = [];
  for (const page of list) {
    const path = `docs/${page.slug ? `${page.slug}/` : ""}`;
    const toRoot = page.slug ? "../../" : "../";
    const doc = render(page, toRoot, copy);
    // One entry for the page and one per section, with the words in it to search.
    const sections = doc.html.split(/(?=<h[2-6] id=")/);
    const words = (html) =>
      plain(html.replace(/<h\d[\s\S]*?<\/h\d>/, "").replace(/<button[\s\S]*?<\/button>|>/g, "$& "))
        .replace(/\s+/g, " ")
        .trim();
    index.push({ path, title: doc.title, text: doc.summary, words: words(sections[0]) });
    doc.headings.forEach((h, i) =>
      index.push({ path: `${path}#${h.id}`, title: h.text, text: doc.title, words: words(sections[i + 1]) }),
    );
    write(
      path,
      shell({
        title: page.slug ? `${doc.title} | switchyard` : "switchyard docs",
        description: doc.summary,
        path,
        toRoot,
        body: docsPage(page, toRoot, doc),
        kind: "docs",
        hashes,
      }),
    );
  }
  writeFileSync(join(out, "search.json"), JSON.stringify(index));
  writeFileSync(
    join(out, "sitemap.xml"),
    `<?xml version="1.0" encoding="UTF-8"?>\n<urlset xmlns="http://www.sitemaps.org/schemas/sitemap/0.9">\n${[
      ...pages.keys(),
    ]
      .filter((p) => p !== "404.html")
      .map((p) => `<url><loc>${siteUrl}/${p}</loc></url>`)
      .join("\n")}\n</urlset>\n`,
  );
  // GitHub Pages runs Jekyll over a site unless this file says not to.
  writeFileSync(join(out, ".nojekyll"), "");

  for (const path of pages.keys()) if (path !== "404.html") written.add(path);
  for (const [, html] of pages)
    for (const [, raw] of html.matchAll(/(?:href|src|poster)="((?:\.\.?\/)+[^"#?]*\.\w+)/g)) {
      const file = raw.replace(/^(\.\.?\/)+/, "");
      if (existsSync(join(out, file))) written.add(file);
    }
  checkLinks(pages);
  return { pages: pages.size, problems: [...new Set(problems)] };
}

if (process.argv[1] === fileURLToPath(import.meta.url)) {
  const check = process.argv.includes("--check");
  const out = check ? mkdtempSync(join(tmpdir(), "switchyard-site-")) : join(here, "dist");
  const result = build(out);
  if (check) rmSync(out, { recursive: true, force: true });
  if (result.problems.length > 0) {
    console.error(
      `The website has ${result.problems.length} problems:\n${result.problems.map((p) => `  ${p}`).join("\n")}`,
    );
    process.exit(1);
  }
  console.log(`${result.pages} pages${check ? ", every link works" : ` in ${out}`} (release ${version})`);
}
