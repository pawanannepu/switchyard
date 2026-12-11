// Strings for the approvals inbox (spec 0011).

export const approvals = {
  title: "Approvals",
  empty: "Nothing waiting for you",
  emptyBody: "When an agent asks to run a command, edit a file or fetch a URL, it shows up here.",
  approve: "Approve",
  deny: "Deny",
  approved: "Approved",
  denied: "Denied",
  message: "Message for the agent",
  messageHint: "Optional. Sent with your next decision.",
  openWorkspace: "Open workspace",
  pending: (n: number) => (n === 1 ? "1 waiting" : `${String(n)} waiting`),
  keys: "j and k to move, a to approve, d to deny, m for a message, Enter to open",
  kinds: {
    command: "Run a command",
    file_edit: "Edit a file",
    fetch: "Fetch a URL",
    mcp_tool: "Use an MCP tool",
    other: "Use a tool",
  },
  in: "in",
  banner: (n: number) =>
    n === 1 ? "The agent is waiting for your permission." : `The agent has ${String(n)} requests waiting.`,
  defaultMode: "Default permission mode",
  defaultModeHint: "How freely the agent may act before asking. A task can override it.",
  modes: {
    default: "Ask for each action",
    acceptEdits: "Accept file edits, ask for the rest",
    plan: "Plan only, change nothing",
    bypassPermissions: "Never ask (use with care)",
  },
  route: "Where to answer",
  routes: {
    inbox: "In switchyard's approvals inbox",
    terminal: "In the agent's own terminal",
  },
  bypassWarning: "The agent will run commands and edit files without asking. The sandbox still applies.",
  already: "That request was already answered or expired.",
} as const;
