import { lazy, Suspense, type ComponentType, type ReactNode } from "react";

/**
 * Tout ce que la version web réduite n'offre pas (plan 83). Ces écrans se chargent à
 * l'ouverture ; `apps/web/vite.config.ts` lit les `import()` de ce fichier pour ne pas
 * les faire garder par la page.
 */
function part<Module, Props extends object>(
  load: () => Promise<Module>,
  pick: (module: Module) => (props: Props) => ReactNode,
): ComponentType<Props> {
  const Part = lazy(async () => ({
    default: pick(await load()),
  })) as unknown as ComponentType<Props>;
  return function Advanced(props: Props) {
    return (
      <Suspense fallback={null}>
        <Part {...props} />
      </Suspense>
    );
  };
}

// Coque
export const AutomationView = part(
  () => import("./automation/AutomationView"),
  (m) => m.AutomationView,
);
export const RealtimeView = part(
  () => import("./realtime/RealtimeView"),
  (m) => m.default,
);
export const SettingsView = part(
  () => import("./settings/SettingsView"),
  (m) => m.SettingsView,
);
export const ListSetting = part(
  () => import("./settings/ListSetting"),
  (m) => m.ListSetting,
);
export const AgentConfirm = part(
  () => import("./settings/AgentServer"),
  (m) => m.AgentConfirm,
);
export const GitBar = part(
  () => import("./git/GitBar"),
  (m) => m.GitBar,
);
export const GitQuestion = part(
  () => import("./git/GitQuestion"),
  (m) => m.GitQuestion,
);

// Outils d'une collection
export const RunnerDialog = part(
  () => import("./runner/RunnerDialog"),
  (m) => m.RunnerDialog,
);
export const CookieDialog = part(
  () => import("./cookies/CookieDialog"),
  (m) => m.CookieDialog,
);
export const TokensDialog = part(
  () => import("./tokens/TokensDialog"),
  (m) => m.TokensDialog,
);
export const GitDialog = part(
  () => import("./git/GitDialog"),
  (m) => m.GitDialog,
);
export const DiagnosticsDialog = part(
  () => import("./variables/DiagnosticsDialog"),
  (m) => m.DiagnosticsDialog,
);
export const WatchDialog = part(
  () => import("./watch/WatchDialog"),
  (m) => m.WatchDialog,
);
export const SpecDialog = part(
  () => import("./specs/SpecDialog"),
  (m) => m.default,
);
export const LoadDialog = part(
  () => import("./load/LoadDialog"),
  (m) => m.default,
);
export const CaptureDialog = part(
  () => import("./capture/CaptureDialog"),
  (m) => m.default,
);
export const PluginsDialog = part(
  () => import("./plugins/PluginsDialog"),
  (m) => m.default,
);
export const AssistantDialog = part(
  () => import("./assistant/AssistantDialog"),
  (m) => m.default,
);

// Arbre, variables et panneau latéral
export const ItemHistoryDialog = part(
  () => import("./git/ItemHistoryDialog"),
  (m) => m.ItemHistoryDialog,
);
export const TeamPanel = part(
  () => import("./variables/TeamPanel"),
  (m) => m.TeamPanel,
);
export const NotesSection = part(
  () => import("./panel/NotesSection"),
  (m) => m.NotesSection,
);
export const GitSection = part(
  () => import("./panel/GitSection"),
  (m) => m.GitSection,
);
export const AssistantChat = part(
  () => import("./assistant/AssistantChat"),
  (m) => m.AssistantChat,
);

// Requête et réponse
export const GraphqlPanel = part(
  () => import("./graphql/GraphqlPanel"),
  (m) => m.default,
);
export const SoapPanel = part(
  () => import("./soap/SoapPanel"),
  (m) => m.default,
);
export const LlmPanel = part(
  () => import("./llm/LlmPanel"),
  (m) => m.default,
);
export const LlmReplyView = part(
  () => import("./llm/LlmReplyView"),
  (m) => m.default,
);
export const ScriptsTab = part(
  () => import("./request/ScriptsTab"),
  (m) => m.ScriptsTab,
);
export const SettingsTab = part(
  () => import("./request/SettingsTab"),
  (m) => m.SettingsTab,
);
export const PluginAuth = part(
  () => import("./plugins/PluginAuth"),
  (m) => m.PluginAuth,
);
export const MatrixDialog = part(
  () => import("./request/MatrixDialog"),
  (m) => m.MatrixDialog,
);
export const FieldBlameDialog = part(
  () => import("./git/FieldBlameDialog"),
  (m) => m.FieldBlameDialog,
);
export const InspectionView = part(
  () => import("./request/InspectionView"),
  (m) => m.default,
);
export const ScriptConsole = part(
  () => import("./request/ScriptConsole"),
  (m) => m.ScriptConsole,
);
export const VisualizerView = part(
  () => import("./request/VisualizerView"),
  (m) => m.VisualizerView,
);
