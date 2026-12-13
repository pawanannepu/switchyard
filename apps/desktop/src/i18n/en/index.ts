// The English catalog: every UI string, by area (spec 0006, AC-8).

import { agents } from "./agents.ts";
import { approvals } from "./approvals.ts";
import { foundation } from "./foundation.ts";
import { terminal } from "./terminal.ts";
import { ui } from "./ui.ts";
import { work } from "./work.ts";

export const en = {
  ...foundation,
  ui,
  work,
  approvals,
  agents,
  terminal,
} as const;
