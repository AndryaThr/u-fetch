import {
  AssistantDialog,
  CaptureDialog,
  CookieDialog,
  DiagnosticsDialog,
  GitDialog,
  LoadDialog,
  PluginsDialog,
  RunnerDialog,
  SpecDialog,
  TokensDialog,
  WatchDialog,
} from "../advanced";
import { HistoryDialog } from "../history/HistoryDialog";
import type { IconName } from "../icons";
import { VariablesDialog } from "../variables/VariablesDialog";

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
  specs: SpecDialog,
  load: LoadDialog,
  capture: CaptureDialog,
  plugins: PluginsDialog,
  assistant: AssistantDialog,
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
  { id: "capture", icon: "app.capture", label: "capture-title" },
  { id: "plugins", icon: "app.plugins", label: "plugins-title" },
  { id: "assistant", icon: "protocol.llm", label: "assistant-title" },
];

/** Outils de la version web réduite. */
export const ESSENTIAL_TOOLS = TOOLS.filter(({ id }) => id === "variables" || id === "history");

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
  return <Screen collectionId={collectionId} onClose={onClose} />;
}
