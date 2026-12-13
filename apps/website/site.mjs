// What the website consists of: its address, and every page of the docs in the
// order the sidebar shows them. The text lives in the repository's own Markdown.

export const repo = "https://github.com/pawanannepu/switchyard";

/** Where the site is served. Set SITE_URL to build it for another address. */
export const siteUrl = (process.env.SITE_URL ?? "https://pawanannepu.github.io/switchyard").replace(/\/$/, "");

/** `slug` is the address under /docs/, `file` the Markdown behind it, from the repository's root. */
export const docs = [
  {
    group: "Get started",
    pages: [
      { slug: "", nav: "Overview", file: "docs/user-guide.md" },
      { slug: "install", nav: "Install", file: "docs/guide/install.md" },
      { slug: "first-task", nav: "Run your first task", file: "docs/guide/first-task.md" },
      { slug: "how-it-works", nav: "How it works", file: "docs/guide/how-it-works.md" },
    ],
  },
  {
    group: "Everyday work",
    pages: [
      { slug: "board", nav: "Follow your agents", file: "docs/guide/board.md" },
      { slug: "approvals", nav: "Answer requests", file: "docs/guide/approvals.md" },
      { slug: "review", nav: "Review and merge", file: "docs/guide/review.md" },
      { slug: "compare", nav: "Compare agents", file: "docs/guide/compare.md" },
      { slug: "pull-requests", nav: "Open a pull request", file: "docs/guide/pull-requests.md" },
      { slug: "limits", nav: "Limits and resuming", file: "docs/guide/limits.md" },
    ],
  },
  {
    group: "Set up",
    pages: [
      { slug: "project-setup", nav: "Set up a project", file: "docs/guide/project-setup.md" },
      { slug: "agents", nav: "Supported agents", file: "docs/guide/agents.md" },
      { slug: "custom-agents", nav: "Custom agents", file: "docs/agents/README.md" },
    ],
  },
  {
    group: "Reference",
    pages: [
      { slug: "sandbox", nav: "The sandbox", file: "docs/guide/sandbox.md" },
      { slug: "configuration", nav: "Configuration", file: "docs/guide/configuration.md" },
      { slug: "shortcuts", nav: "Keyboard shortcuts", file: "docs/guide/shortcuts.md" },
      { slug: "privacy", nav: "Privacy and security", file: "docs/guide/privacy.md" },
      { slug: "troubleshooting", nav: "Troubleshooting", file: "docs/guide/troubleshooting.md" },
    ],
  },
  {
    group: "Project",
    pages: [
      { slug: "changelog", nav: "Changelog", file: "CHANGELOG.md" },
      { slug: "contributing", nav: "Contributing", file: "docs/contributing.md" },
    ],
  },
];
