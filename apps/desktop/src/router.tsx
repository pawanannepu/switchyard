import {
  createMemoryHistory,
  createRootRoute,
  createRoute,
  createRouter,
  lazyRouteComponent,
} from "@tanstack/react-router";
import { AgentsScreen } from "./features/agents/AgentsScreen.tsx";
import { InboxScreen } from "./features/approvals/InboxScreen.tsx";
import { BoardScreen } from "./features/board/BoardScreen.tsx";
import { CompareScreen } from "./features/compare/CompareScreen.tsx";
import { HistoryScreen } from "./features/history/HistoryScreen.tsx";
import { UsageScreen } from "./features/usage/UsageScreen.tsx";
import { ProjectSettingsScreen } from "./features/project/ProjectSettingsScreen.tsx";
import { SettingsScreen } from "./features/settings/SettingsScreen.tsx";
import { WorkspaceScreen } from "./features/workspace/WorkspaceScreen.tsx";
import { Broken, NotFound } from "./shell/Broken.tsx";
import { Shell } from "./shell/Shell.tsx";
import { setPathReader } from "./shell/slots.tsx";

const root = createRootRoute({ component: Shell });
const board = createRoute({ getParentRoute: () => root, path: "/", component: () => <BoardScreen /> });
const project = createRoute({
  getParentRoute: () => root,
  path: "/project/$projectId",
  component: function ProjectRoute() {
    const { projectId } = project.useParams();
    return <BoardScreen key={projectId} projectId={projectId} />;
  },
});
const projectSettings = createRoute({
  getParentRoute: () => root,
  path: "/project/$projectId/settings",
  component: function ProjectSettingsRoute() {
    const { projectId } = projectSettings.useParams();
    return <ProjectSettingsScreen key={projectId} projectId={projectId} />;
  },
});
const task = createRoute({
  getParentRoute: () => root,
  path: "/task/$taskId",
  component: function TaskRoute() {
    const { taskId } = task.useParams();
    return <CompareScreen key={taskId} taskId={taskId} />;
  },
});
const workspace = createRoute({
  getParentRoute: () => root,
  path: "/workspace/$workspaceId",
  validateSearch: (search: Record<string, unknown>): { tab?: string } =>
    typeof search.tab === "string" ? { tab: search.tab } : {},
  component: function WorkspaceRoute() {
    const { workspaceId } = workspace.useParams();
    const { tab } = workspace.useSearch();
    return <WorkspaceScreen key={workspaceId} workspaceId={workspaceId} tab={tab ?? "terminal"} />;
  },
});
const inbox = createRoute({ getParentRoute: () => root, path: "/inbox", component: InboxScreen });
const agentsRoute = createRoute({ getParentRoute: () => root, path: "/agents", component: AgentsScreen });
const history = createRoute({ getParentRoute: () => root, path: "/history", component: HistoryScreen });
const usage = createRoute({ getParentRoute: () => root, path: "/usage", component: UsageScreen });
const settings = createRoute({ getParentRoute: () => root, path: "/settings", component: SettingsScreen });
// Loaded on demand so xterm.js stays out of the main bundle.
const loadCheck = createRoute({
  getParentRoute: () => root,
  path: "/dev/load",
  component: lazyRouteComponent(() => import("./screens/LoadCheck.tsx"), "LoadCheck"),
});

const routes = [board, project, projectSettings, task, workspace, inbox, agentsRoute, history, usage, settings];

/** Where you were, for a page that reloads. A new window starts on the board. */
const PLACE = "sy.place";
function lastPlace(): string {
  try {
    return sessionStorage.getItem(PLACE) ?? "/";
  } catch {
    return "/";
  }
}

// Memory history: the webview has no address bar; deep links (notification
// clicks, the command palette) navigate by route.
export const router = createRouter({
  routeTree: root.addChildren(__SWITCHYARD_DEVTOOLS__ ? [...routes, loadCheck] : routes),
  history: createMemoryHistory({ initialEntries: [lastPlace()] }),
  defaultErrorComponent: Broken,
  defaultNotFoundComponent: NotFound,
});

router.subscribe("onResolved", ({ toLocation }) => {
  try {
    sessionStorage.setItem(PLACE, toLocation.href);
  } catch {
    // Then a reload starts on the board.
  }
});
setPathReader(() => router.state.location.pathname);

declare module "@tanstack/react-router" {
  interface Register {
    router: typeof router;
  }
}
