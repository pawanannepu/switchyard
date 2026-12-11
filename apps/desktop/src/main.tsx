import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import { RouterProvider } from "@tanstack/react-router";
import "./ui/tokens.css";
import "./ui/base.css";
import "./ui/components.css";
import "./shell/shell.css";
import "./styles.css";
import "./engine/store.ts";
import "./engine/settings.ts";
import "./features/approvals/store.ts";
import "./features/work/queue.ts";
import { bootTheme } from "./ui/theme.ts";
import { router } from "./router.tsx";
import { installGlobalHandlers } from "./log.ts";

installGlobalHandlers();
bootTheme();

const container = document.getElementById("root");
if (container) {
  createRoot(container).render(
    <StrictMode>
      <RouterProvider router={router} />
    </StrictMode>,
  );
}
