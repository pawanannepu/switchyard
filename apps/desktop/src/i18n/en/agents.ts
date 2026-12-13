// Strings for agents, detection and onboarding (specs 0015, 0016).

export const agents = {
  title: "Agents",
  intro:
    "switchyard drives the agent CLIs you already use, as they're installed and signed in on this Mac. It never reads their login tokens.",
  checkAgain: "Check again",
  checkAgainHint: "Reads your shell's PATH again, then looks for each agent",
  checking: "Checking…",
  signedIn: "Signed in",
  notSignedIn: "Not signed in",
  missing: "Not installed",
  unknownSignIn: "Installed",
  notChecked: "Not checked yet",
  generics: {
    title: "Custom CLI agents",
    intro:
      "Add any command line agent with a small JSON config: its command, arguments and how to tell its status from its output.",
    add: "Add custom agent",
    edit: (name: string) => `Edit ${name}`,
    remove: (name: string) => `Remove ${name}`,
    removeTitle: (name: string) => `Remove ${name}?`,
    removeBody: "Workspaces that used it keep their history. New tasks can't use it.",
    menu: (name: string) => `Actions for ${name}`,
    editConfig: "Edit its config",
    copyConfig: "Copy its config",
    copy: (name: string) => `Copy ${name}'s config`,
    copied: "Config copied. Share it as a .json file.",
    config: "Config (JSON)",
    configHint: "Placeholders: {prompt}, {model}, {cwd}, {session}. See docs/agents/README.md.",
    save: "Save agent",
    saved: (name: string) => `Saved ${name}`,
    removed: (name: string) => `Removed ${name}`,
    invalidJson: (message: string) => `That isn't valid JSON: ${message}`,
    none: "No custom agents yet.",
  },
  welcome: {
    skip: "Skip setup",
    back: "Back",
    next: "Continue",
    progress: "Setup steps",
    steps: ["Your Mac", "Agents", "First project", "First task"],
    step: (n: number, total: number, title: string) => `Step ${String(n)} of ${String(total)}: ${title}`,
    pages: [
      {
        title: "Welcome to switchyard",
        intro: "Run several coding agents at once, each in its own copy of your project. This takes about two minutes.",
      },
      {
        title: "Your agents",
        intro: "switchyard uses the agents you already have, signed in as you are. It never reads their login tokens.",
      },
      {
        title: "Add your first project",
        intro:
          "Choose its folder. If it isn't a git repository yet, you can make it one here. Agents work in copies of it, never in the folder itself.",
      },
      {
        title: "Start your first task",
        intro: "Describe a small change. You watch the agent work, and nothing is merged before you reviewed it.",
      },
    ],
    machine: {
      checking: "Checking your Mac…",
      git: "Git",
      gitOk: (v: string) => `Version ${v} is ready.`,
      shell: "Shell environment",
      shellOk: "Read from your login shell, so agents you installed with Homebrew or npm are found.",
      shellFallback:
        "Your login shell didn't answer in time, so only the usual folders are searched. Fix your shell's startup files, then check again.",
      sandbox: "Sandbox",
      sandboxOk: "Agents can write only to their own copy of the project.",
      sandboxNo: "There is none here, so agents can write wherever you can.",
    },
    agentsNone: "No agent is installed yet. Install one of these, then check again.",
    taskPlaceholder: "For example: Add a --version flag to the CLI that prints the package version.",
    start: "Start the task",
    finish: "Go to the board",
  },
} as const;
