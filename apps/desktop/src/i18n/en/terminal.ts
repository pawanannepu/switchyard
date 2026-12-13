// Strings for the terminals (spec 0032, AC-8 to AC-11).

export const terminal = {
  /** Where the address goes is always shown, whatever the link's text says. */
  linkHint: (key: string) => `${key} click to open`,
  linkTitle: "Open this link?",
  linkBody: (shown: string, host: string) => `It reads “${shown}”, but goes to ${host}.`,
  linkOpen: "Open link",
  latest: "Jump to latest",
  find: "Find in terminal",
  findPlaceholder: "Find",
  matches: (at: number, of: number, more: boolean) => `${String(at)} of ${String(of)}${more ? "+" : ""}`,
  noMatches: "No matches",
  previous: "Previous match",
  next: "Next match",
  closeFind: "Close find",
  paused: "This terminal fell behind the agent, so it paused.",
  resume: "Show it live again",
  gone: "Nothing is left of this run's output.",
  focus: "Type in the terminal",
  leave: "Press Command L to leave the terminal.",
} as const;
