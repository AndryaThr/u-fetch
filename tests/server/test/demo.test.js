import assert from "node:assert/strict";
import { readdirSync, readFileSync } from "node:fs";
import { describe, it } from "node:test";
import { fileURLToPath } from "node:url";
import { useServer } from "./helpers.js";

const t = useServer();
const DEMO = fileURLToPath(new URL("../../../examples/demo/", import.meta.url));
const LLM_PATHS = {
  openai: "/chat/completions",
  anthropic: "/v1/messages",
  ollama: "/api/chat",
};

/** `MÉTHODE /chemin` appelés par un fichier de requête ; gRPC et MQTT n'ont pas de route HTTP. */
function callsOf(file, text) {
  const value = (key) => new RegExp(`^\\s*${key}: "?([^"\\n]*)"?$`, "m").exec(text)?.[1];
  const path = (value("url") ?? "").replace(/^\{\{\w+\}\}/, "").replace(/\?.*$/, "");
  const kind = /\.(\w+)\.yaml$/.exec(file)[1];
  const transport = value("transport");
  switch (kind) {
    case "req":
    case "sse":
      return [`${value("method") ?? "GET"} ${path}`];
    case "soap":
      return [`POST ${path}`];
    case "gql":
      return [`${{ get: "GET", ws: "WS" }[transport] ?? "POST"} ${path}`];
    case "ws":
      return [`WS ${path}`];
    case "sio":
      return [`SIO ${value("path")}`];
    case "llm":
      return [`POST ${path}${LLM_PATHS[value("provider")]}`];
    case "mcp":
      // Une session s'ouvre, s'écoute puis se ferme sur la même adresse.
      return transport === "http" ? ["POST", "GET", "DELETE"].map((m) => `${m} ${path}`) : [];
    default:
      return [];
  }
}

const covers = (route, call) => {
  const [method, path] = call.split(" ");
  if (route.method !== "ANY" && route.method !== method) return false;
  const pattern = route.path.replace(/:\w+/g, "[^/]+").replace(/\*$/, ".+");
  return new RegExp(`^${pattern}$`).test(path);
};

describe("collections de démonstration (plan 78)", () => {
  it("appellent chaque route du serveur", async () => {
    const calls = readdirSync(DEMO, { recursive: true })
      .filter((file) => /[\\/]collection[\\/].*\.\w+\.yaml$/.test(file))
      .flatMap((file) => callsOf(file, readFileSync(DEMO + file, "utf8")));
    const { routes } = (await t.json("/")).body;
    const missing = routes.filter((route) => !calls.some((call) => covers(route, call)));
    assert.deepEqual(
      missing.map((route) => `${route.method} ${route.path}`),
      [],
    );
  });
});
