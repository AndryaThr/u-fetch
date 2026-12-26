import type { Feature } from "../features";
import type { IconName } from "../icons";

/**
 * Pages de l'écran des paramètres (plan 78) : les catégories de settings.yaml, regroupées
 * par usage. Un paramètre va dans la première page qui le réclame.
 */
export const PAGES = [
  { id: "appearance", icon: "app.theme-light" },
  { id: "fonts", icon: "app.fonts" },
  { id: "general", icon: "app.settings" },
  { id: "requests", icon: "action.send" },
  { id: "network", icon: "protocol.http" },
  { id: "editor", icon: "action.code" },
  { id: "history", icon: "app.history" },
  { id: "git", icon: "git.branch" },
  { id: "security", icon: "env.protected" },
  { id: "agents", icon: "protocol.llm" },
  { id: "tools", icon: "app.specs" },
  { id: "shortcuts", icon: "app.command" },
] as const satisfies readonly { id: string; icon: IconName }[];
export type PageId = (typeof PAGES)[number]["id"];

const APPEARANCE =
  /^general\.(theme|colorScheme|accentColor|density|style|borders|radius|gap|methodStyle)$/;
const NETWORK =
  /^requestDefaults\.(timeoutMs|connectTimeoutMs|verifyTls|tls\w+|httpVersion|useAltSvc|proxy|dnsOverrides|ipPreference)$/;

const CATEGORIES: Record<string, PageId> = {
  fonts: "fonts",
  requestDefaults: "requests",
  proxy: "network",
  caCertificates: "network",
  clientCertificates: "network",
  editor: "editor",
  response: "editor",
  history: "history",
  git: "git",
  security: "security",
  scripts: "security",
  mcpServer: "agents",
  assistant: "agents",
  contracts: "tools",
  captureProxy: "tools",
  shortcuts: "shortcuts",
};

/** Page d'un paramètre ; une catégorie nouvelle va dans « Général » plutôt que nulle part. */
export function pageOf(path: string): PageId {
  if (APPEARANCE.test(path)) return "appearance";
  if (NETWORK.test(path)) return "network";
  return CATEGORIES[path.split(".")[0]!] ?? "general";
}

/** Fonction dont une catégorie dépend : absente de l'hôte, ses réglages n'ont pas d'effet. */
export const CATEGORY_FEATURE: Record<string, Feature> = {
  git: "git",
  mcpServer: "mcp",
  captureProxy: "capture",
};
