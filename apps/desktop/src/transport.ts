import { createTransport } from "@u-fetch/ui";
import { Channel, invoke } from "@tauri-apps/api/core";

// WebView2 sert les schémas custom via http://<schéma>.localhost ; construit sans
// littéral `http://`, le contrôle hors ligne interdisant toute URL externe dans le bundle.
const windows = navigator.userAgent.includes("Windows");
const bodies = `${windows ? "http" : "uf"}://${windows ? "uf.localhost" : "localhost"}`;

/** Transport de l'app desktop : l'IPC Tauri, et `uf://` pour les réponses. */
export const tauriTransport = createTransport({
  invoke: (command, args) =>
    invoke(
      command,
      Object.fromEntries(
        Object.entries(args).map(([name, value]) => [
          name,
          typeof value === "function" ? new Channel(value as (message: unknown) => void) : value,
        ]),
      ),
    ),
  readBody: (path, signal) => fetch(bodies + path, { signal }),
  frame: `${bodies}/frame`,
  native: true,
});
