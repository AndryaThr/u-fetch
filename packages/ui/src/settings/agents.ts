import type { AgentEvent, AgentServer, CoreError } from "../bindings";
import { createSignal, watch, type Accessor } from "../reactive";
import type { Transport } from "../transport";
import type { Settings } from "./settings";

export type AgentAsk = Extract<AgentEvent, { type: "ask" }>;

export interface Agents {
  /** Serveur MCP en marche : adresse et jeton. */
  server: Accessor<AgentServer | undefined>;
  error: Accessor<CoreError | undefined>;
  /** Actions d'agents qui attendent un accord, la plus ancienne d'abord. */
  asks: Accessor<readonly AgentAsk[]>;
  answer(id: string, allow: boolean): void;
  dispose(): void;
}

/** Le port se tape chiffre par chiffre : le serveur attend la fin de la saisie. */
const PAUSE_MS = 400;

/** Serveur MCP de l'application (plan 52) : suit les paramètres et porte les demandes d'accord. */
export function createAgents(transport: Transport, settings: Settings): Agents {
  const [server, setServer] = createSignal<AgentServer>();
  const [error, setError] = createSignal<CoreError>();
  const [asks, setAsks] = createSignal<readonly AgentAsk[]>([]);
  let applied: string | undefined;
  let timer: ReturnType<typeof setTimeout> | undefined;

  const sync = async () => {
    try {
      setServer((await transport.agentServerSync()) ?? undefined);
      setError(undefined);
    } catch (e) {
      setServer(undefined);
      setError(e as CoreError);
    }
  };
  const stop = watch([settings.effective], () => {
    if (!settings.effective()) return;
    const wanted = settings.get("mcpServer.enabled") === true;
    const key = wanted
      ? JSON.stringify([settings.get("mcpServer"), settings.get("general.language")])
      : "";
    // Serveur éteint, au premier passage : rien à lancer.
    if (key === (applied ?? "")) return;
    applied = key;
    clearTimeout(timer);
    timer = setTimeout(() => void sync(), PAUSE_MS);
  });
  // Pas de serveur MCP dans la version web réduite.
  if (!transport.essential) {
    void transport.onAgentEvent((event) => {
      if (event.type === "ask") setAsks((all) => [...all, event]);
      else setAsks((all) => all.filter((ask) => ask.id !== event.id));
    });
  }

  return {
    server,
    error,
    asks,
    answer(id, allow) {
      setAsks((all) => all.filter((ask) => ask.id !== id));
      void transport.agentServerAnswer(id, allow);
    },
    dispose() {
      clearTimeout(timer);
      stop();
    },
  };
}
