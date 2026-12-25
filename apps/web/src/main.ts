import { mount } from "@u-fetch/ui";
import "@u-fetch/ui/styles.css";
import { ask, notice } from "./dialogs";
import { connect, REFUSED } from "./transport-agent";

const TOKEN = "u-fetch-agent-token";

/** Jeton du lien affiché par `ufetch serve`, retiré aussitôt de l'adresse. */
function tokenFromLink(): string | null {
  const token = new URLSearchParams(location.hash.slice(1)).get("token");
  if (token) {
    sessionStorage.setItem(TOKEN, token);
    history.replaceState(null, "", location.pathname + location.search);
  }
  return token ?? sessionStorage.getItem(TOKEN);
}

/** Demande le jeton jusqu'à ce que l'agent l'accepte. */
async function pair() {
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
        const agent = await connect(location.origin, token.trim());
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

const agent = await pair();
mount(document.getElementById("root")!, agent.transport);
void agent.closed.then(async () => {
  // Les flux ouverts sont perdus : la page repart de l'état de l'agent.
  await notice("web-agent-lost-title", "web-agent-lost-text", "web-agent-retry");
  location.reload();
});
