// The site works without this file. It adds the play button, the diagram's
// entrance, copy buttons, search and the marker in "On this page".
const root = document.body.dataset.root;
const $ = (s, el = document) => el.querySelector(s);
const $$ = (s, el = document) => [...el.querySelectorAll(s)];

// The demo: our own button first, then the browser's controls.
const video = $(".film video");
if (video) {
  const play = $(".play");
  video.controls = false;
  play.hidden = false;
  play.addEventListener("click", () => {
    play.hidden = true;
    video.controls = true;
    video.focus();
    void video.play();
  });
}

// The track diagram draws itself once, when it comes into view.
if (!matchMedia("(prefers-reduced-motion: reduce)").matches && "IntersectionObserver" in window) {
  const seen = new IntersectionObserver(
    (entries) => {
      for (const e of entries)
        if (e.isIntersecting) {
          e.target.classList.add("drawn");
          seen.unobserve(e.target);
        }
    },
    { threshold: 0.35 },
  );
  for (const d of $$(".diagram")) {
    d.classList.add("drawing");
    seen.observe(d);
  }
}

for (const button of $$("[data-copy]")) {
  if (!navigator.clipboard) break;
  button.hidden = false;
  button.addEventListener("click", async () => {
    await navigator.clipboard.writeText($("code", button.parentElement).textContent);
    button.textContent = "Copied";
    setTimeout(() => (button.textContent = "Copy"), 1600);
  });
}

// Small screens start with the list of pages folded.
const side = $(".side");
if (side && matchMedia("(max-width: 900px)").matches) side.open = false;

// "On this page" marks the section you're reading.
const links = new Map($$(".toc a").map((a) => [a.hash.slice(1), a]));
if (links.size > 0) {
  const mark = () => {
    const past = [...links.keys()].filter((id) => document.getElementById(id).getBoundingClientRect().top < 140);
    const now = past.at(-1);
    for (const [id, a] of links) a.classList.toggle("here", id === now);
  };
  addEventListener("scroll", mark, { passive: true });
  mark();
}

// Search, over an index the build writes.
const open = $("[data-search]");
if (open && "showModal" in HTMLDialogElement.prototype) {
  open.hidden = false;
  const dialog = document.createElement("dialog");
  dialog.className = "search";
  dialog.setAttribute("aria-label", "Search the docs");
  dialog.innerHTML =
    '<input type="text" role="combobox" aria-expanded="true" aria-controls="found" aria-autocomplete="list" autocomplete="off" spellcheck="false" aria-label="Search the docs" placeholder="Search the docs"><ul id="found" role="listbox" aria-label="Results"></ul><p role="status"></p>';
  document.body.append(dialog);
  const input = $("input", dialog);
  const list = $("ul", dialog);
  const status = $("p", dialog);
  let index;
  let at = 0;

  const select = (n) => {
    const items = $$("li", list);
    at = Math.max(0, Math.min(n, items.length - 1));
    items.forEach((li, i) => li.setAttribute("aria-selected", String(i === at)));
    items[at]?.scrollIntoView({ block: "nearest" });
    input.setAttribute("aria-activedescendant", items[at]?.id ?? "");
  };
  const find = () => {
    const words = input.value.toLowerCase().split(/\s+/).filter(Boolean);
    // Counts where a word of the text starts with what you typed: "port" finds ports, not support.
    const starts = (text, w) =>
      new RegExp(`(^|[^\\p{L}\\p{N}])${w.replace(/[\\^$.*+?()[\]{}|/]/g, "\\$&")}`, "iu").test(text);
    const score = (entry) => {
      let total = 0;
      for (const w of words) {
        const n = starts(entry.title, w) ? 6 : starts(entry.text, w) ? 2 : starts(entry.words, w) ? 2 : 0;
        if (n === 0) return 0;
        total += n;
      }
      return total + (entry.path.includes("#") ? 0 : 1);
    };
    const found = words.length
      ? index
          .map((entry) => [score(entry), entry])
          .filter(([n]) => n > 0)
          .sort((a, b) => b[0] - a[0])
          .slice(0, 12)
          .map(([, entry]) => entry)
      : index.filter((entry) => !entry.path.includes("#"));
    list.replaceChildren(
      ...found.map((entry, i) => {
        const li = document.createElement("li");
        li.id = `found-${i}`;
        li.role = "option";
        const a = document.createElement("a");
        a.href = root + entry.path;
        a.tabIndex = -1;
        const title = document.createElement("b");
        title.textContent = entry.title;
        const text = document.createElement("span");
        text.textContent = entry.text;
        a.append(title, text);
        li.append(a);
        return li;
      }),
    );
    status.textContent = found.length ? "" : `Nothing found for “${input.value}”`;
    status.hidden = found.length > 0;
    select(0);
  };
  const show = async () => {
    if (dialog.open) return;
    dialog.showModal();
    index ??= await (await fetch(`${root}search.json`)).json();
    input.select();
    find();
  };
  open.addEventListener("click", show);
  input.addEventListener("input", find);
  dialog.addEventListener("click", (e) => {
    if (e.target === dialog || e.target.closest("a")) dialog.close();
  });
  dialog.addEventListener("keydown", (e) => {
    if (e.key === "ArrowDown") select(at + 1);
    else if (e.key === "ArrowUp") select(at - 1);
    else if (e.key === "Enter") $$("a", list)[at]?.click();
    else return;
    e.preventDefault();
  });
  addEventListener("keydown", (e) => {
    const typing = e.target.closest?.("input, textarea, select, [contenteditable]");
    if ((e.key === "/" && !typing && !e.metaKey && !e.ctrlKey) || (e.key === "k" && (e.metaKey || e.ctrlKey))) {
      e.preventDefault();
      void show();
    }
  });
}
