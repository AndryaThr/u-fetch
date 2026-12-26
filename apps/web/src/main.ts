import { defaultTheme, mount as show, type Transport } from "@u-fetch/ui";
import "@u-fetch/ui/styles.css";
import { corsBanner, storageBanner } from "./banner";
import { ask, notice } from "./dialogs";
import { connect, REFUSED } from "./transport-agent";
import type { Relay } from "./core/shared";
import type { Connection } from "./page";
import { welcome } from "./welcome";

const TOKEN = "u-fetch-agent-token";
/** Agent choisi depuis une page qu'il ne sert pas. */
const AGENT = "u-fetch-agent-origin";

/** Relais d'équipe, gardé d'une visite à l'autre comme son lien dans un marque-page. */
const RELAY = "u-fetch-relay";

/** L'agent qui sert cette page le dit par `Server-Timing`, lisible sans requête. */
const servedByAgent = () =>
  (performance.getEntriesByType("navigation")[0] as PerformanceNavigationTiming).serverTiming.some(
    ({ name }) => name === "u-fetch-agent",
  );

/** Jeton du lien affiché par `ufetch serve`, retiré aussitôt de l'adresse. */
function tokenFromLink(): string | null {
  const token = new URLSearchParams(location.hash.slice(1)).get("token");
  if (token) {
    sessionStorage.setItem(TOKEN, token);
    history.replaceState(null, "", location.pathname + location.search);
  }
  return token ?? sessionStorage.getItem(TOKEN);
}

/** Relais du lien `https://relais/#relay=<jeton>`, sinon le dernier choisi. */
function savedRelay(): Relay | null {
  const token = new URLSearchParams(location.hash.slice(1)).get("relay");
  if (token) {
    saveRelay({ url: location.origin, token });
    history.replaceState(null, "", location.pathname + location.search);
  }
  return JSON.parse(localStorage.getItem(RELAY) ?? "null") as Relay | null;
}

const saveRelay = (relay: Relay) => localStorage.setItem(RELAY, JSON.stringify(relay));

/** Demande le jeton jusqu'à ce que l'agent `origin` l'accepte. */
async function pair(origin: string): Promise<Connection> {
  let token = tokenFromLink();
  let refused = false;
  for (;;) {
    token ??= await ask({
      title: "web-pair-title",
      text: "web-pair-text",
      label: "web-pair-token",
      action: "web-pair-connect",
      error: refused ? "web-pair-refused" : undefined,
    });
    if (token) {
      try {
        const agent = await connect(origin, token.trim());
        sessionStorage.setItem(TOKEN, token.trim());
        return agent;
      } catch (reason) {
        if (reason !== REFUSED) {
          await notice("web-agent-lost-title", "web-agent-lost-text", "web-agent-retry");
          continue;
        }
        sessionStorage.removeItem(TOKEN);
        refused = true;
      }
    }
    token = null;
  }
}

/** Passe par un agent ou un relais, dont l'utilisateur colle le lien. */
async function pairDirect() {
  const typed = await ask({
    title: "web-pair-title",
    text: "web-pair-direct-text",
    args: { origin: location.origin },
    label: "web-pair-address",
    action: "web-pair-connect",
    cancel: true,
  });
  if (!typed) return;
  const link = URL.canParse(typed.trim()) ? new URL(typed.trim()) : null;
  const given = new URLSearchParams(link?.hash.slice(1));
  const team = given.get("relay");
  if (link && team) {
    saveRelay({ url: link.origin, token: team });
    location.reload();
    return;
  }
  const token = link ? given.get("token") : typed.trim();
  sessionStorage.setItem(AGENT, link?.origin ?? "http://127.0.0.1:7717");
  if (token) sessionStorage.setItem(TOKEN, token);
  location.reload();
}

/**
 * Garde l'application hors ligne. Chez un hébergeur qui n'isole pas la page, c'est
 * aussi le service worker qui l'isole : elle se recharge alors une fois.
 */
async function install(): Promise<void> {
  if (!import.meta.env.PROD || !("serviceWorker" in navigator)) return;
  const workers = navigator.serviceWorker;
  await workers.register("sw.js");
  if (crossOriginIsolated || workers.controller) return;
  await workers.ready;
  location.reload();
  await new Promise<never>(() => {});
}

// Les dialogues d'avant l'interface ont déjà ses couleurs.
const stopTheme = defaultTheme();
const mount = (transport: Transport) => {
  stopTheme();
  show(document.getElementById("root")!, transport);
};
const agent = servedByAgent() ? location.origin : sessionStorage.getItem(AGENT);
if (agent) {
  const { transport, closed } = await pair(agent);
  mount(transport);
  void closed.then(async () => {
    // Les flux ouverts sont perdus : la page repart de l'état de l'agent.
    await notice("web-agent-lost-title", "web-agent-lost-text", "web-agent-retry");
    location.reload();
  });
} else {
  await welcome(pairDirect);
  if (!crossOriginIsolated) await install().catch(console.error);
  const { coreFree, startCore, TAKEN } = await import("./transport-wasm");
  const seed = import.meta.env.DEV ? await (await import("./demo")).demo() : null;
  for (;;) {
    try {
      const { transport, closed } = await startCore(savedRelay(), () => corsBanner(pairDirect));
      await seed?.(transport);
      mount(transport);
      void storageBanner();
      // Après le démarrage, pour ne pas le ralentir.
      if (crossOriginIsolated) void install().catch(console.error);
      void closed.then(async () => {
        await notice("web-core-lost-title", "web-core-lost-text", "web-core-reload");
        location.reload();
      });
      break;
    } catch (reason) {
      if (reason === TAKEN) {
        await notice("web-core-title", "web-core-taken", "web-agent-retry", coreFree());
        continue;
      }
      console.error(reason);
      await notice("web-core-title", "web-core-failed", "web-agent-retry");
      location.reload();
    }
  }
}
