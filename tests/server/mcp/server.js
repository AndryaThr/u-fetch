// Serveur MCP factice (plan 51), commun à stdio et à HTTP.
import { spawn } from "node:child_process";
import { McpServer, ResourceTemplate } from "@modelcontextprotocol/sdk/server/mcp.js";
import { z } from "zod";

const text = (value) => ({ content: [{ type: "text", text: String(value) }] });

export function mcpServer() {
  const server = new McpServer(
    { name: "u-fetch-test", version: "1.0.0" },
    { capabilities: { logging: {} }, instructions: "Serveur de test." },
  );
  server.registerTool(
    "get_weather",
    {
      description: "Météo d'une ville",
      inputSchema: {
        city: z.string().describe("Ville"),
        unit: z.enum(["c", "f"]).default("c"),
        days: z.number().int().optional(),
      },
      outputSchema: { city: z.string(), temperature: z.number() },
    },
    ({ city, unit }) => {
      const structuredContent = { city, temperature: unit === "f" ? 68 : 20 };
      return { ...text(JSON.stringify(structuredContent)), structuredContent };
    },
  );
  server.registerTool("fail", { description: "Échoue toujours" }, () => ({
    ...text("panne"),
    isError: true,
  }));
  server.registerTool(
    "slow",
    { description: "Avance par étapes", inputSchema: { steps: z.number().int().default(3) } },
    async ({ steps }, extra) => {
      for (let step = 1; step <= steps; step++) {
        await server.server.sendLoggingMessage(
          { level: "info", data: `étape ${step}` },
          extra.sessionId,
        );
        await new Promise((resolve) => setTimeout(resolve, 5));
      }
      return text("fini");
    },
  );
  server.registerTool(
    "env",
    { description: "Variable d'environnement", inputSchema: { name: z.string() } },
    ({ name }) => text(process.env[name] ?? ""),
  );
  server.registerTool(
    "spawn",
    { description: "Lance un processus qui dure ; rend les deux identifiants" },
    () => {
      const child = spawn(process.execPath, ["-e", "setInterval(() => {}, 1000)"], {
        stdio: "ignore",
        windowsHide: true,
      });
      return text(JSON.stringify([process.pid, child.pid]));
    },
  );
  server.registerResource(
    "accueil",
    "test://accueil",
    { description: "Texte d'accueil", mimeType: "text/plain" },
    (uri) => ({ contents: [{ uri: uri.href, mimeType: "text/plain", text: "Bonjour" }] }),
  );
  server.registerResource(
    "article",
    new ResourceTemplate("test://articles/{id}", { list: undefined }),
    { description: "Article par identifiant" },
    (uri, { id }) => ({ contents: [{ uri: uri.href, text: `Article ${id}` }] }),
  );
  server.registerPrompt(
    "saluer",
    { description: "Salue quelqu'un", argsSchema: { nom: z.string() } },
    ({ nom }) => ({
      messages: [{ role: "user", content: { type: "text", text: `Salue ${nom}.` } }],
    }),
  );
  return server;
}
