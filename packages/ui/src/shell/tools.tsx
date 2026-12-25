import { lazy, Suspense } from "react";
import { CookieDialog } from "../cookies/CookieDialog";
import { GitDialog } from "../git/GitDialog";
import { HistoryDialog } from "../history/HistoryDialog";
import type { IconName } from "../icons";
import { RunnerDialog } from "../runner/RunnerDialog";
import { TokensDialog } from "../tokens/TokensDialog";
import { DiagnosticsDialog } from "../variables/DiagnosticsDialog";
import { VariablesDialog } from "../variables/VariablesDialog";
import { WatchDialog } from "../watch/WatchDialog";

/** Outils d'une collection, ouverts depuis le rail ou la palette. */
const DIALOGS = {
  variables: VariablesDialog,
  runner: RunnerDialog,
  history: HistoryDialog,
  cookies: CookieDialog,
  tokens: TokensDialog,
  git: GitDialog,
  diagnostics: DiagnosticsDialog,
  watch: WatchDialog,
  // Emporte l'éditeur YAML : chargé à l'ouverture.
  specs: lazy(() => import("../specs/SpecDialog")),
  load: lazy(() => import("../load/LoadDialog")),
  mock: lazy(() => import("../mock/MockDialog")),
  capture: lazy(() => import("../capture/CaptureDialog")),
  plugins: lazy(() => import("../plugins/PluginsDialog")),
  assistant: lazy(() => import("../assistant/AssistantDialog")),
};
export type Tool = keyof typeof DIALOGS;

export const TOOLS: readonly { id: Tool; icon: IconName; label: string }[] = [
  { id: "variables", icon: "env.manage", label: "variables-title" },
  { id: "runner", icon: "action.run", label: "runner-title" },
  { id: "history", icon: "app.history", label: "history-title" },
  { id: "cookies", icon: "app.cookies", label: "cookies-title" },
  { id: "tokens", icon: "app.tokens", label: "tokens-title" },
  { id: "git", icon: "git.branch", label: "git-title" },
  { id: "diagnostics", icon: "action.check", label: "diagnostics-title" },
  { id: "watch", icon: "action.watch", label: "watch-title" },
  { id: "load", icon: "app.load", label: "load-title" },
  { id: "specs", icon: "app.specs", label: "spec-title" },
  { id: "mock", icon: "app.mock", label: "mock-title" },
  { id: "capture", icon: "app.capture", label: "capture-title" },
  { id: "plugins", icon: "app.plugins", label: "plugins-title" },
  { id: "assistant", icon: "protocol.llm", label: "assistant-title" },
];

export function ToolDialog({
  tool,
  collectionId,
  onClose,
}: {
  tool: Tool;
  collectionId: string;
  onClose(): void;
}) {
  const Screen = DIALOGS[tool];
  return (
    <Suspense>
      <Screen collectionId={collectionId} onClose={onClose} />
    </Suspense>
  );
}
