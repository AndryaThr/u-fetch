// Serveur MCP minimal en stdio, sans dépendance : un message JSON-RPC par ligne.
import { createInterface } from "node:readline";

const TOOL = {
  name: "additionner",
  description: "Additionne deux nombres",
  inputSchema: {
    type: "object",
    properties: { a: { type: "number" }, b: { type: "number" } },
    required: ["a", "b"],
  },
};

const METHODS = {
  initialize: ({ protocolVersion }) => ({
    protocolVersion,
    capabilities: { tools: {} },
    serverInfo: { name: "demo", version: "1.0.0" },
  }),
  ping: () => ({}),
  "tools/list": () => ({ tools: [TOOL] }),
  "tools/call": ({ name, arguments: { a, b } }) => {
    if (name !== TOOL.name) throw new Error(`outil inconnu : ${name}`);
    return { content: [{ type: "text", text: String(Number(a) + Number(b)) }] };
  },
};

createInterface({ input: process.stdin }).on("line", (line) => {
  const { id, method, params } = JSON.parse(line);
  if (id === undefined) return; // Une notification n'attend pas de réponse.
  const reply = { jsonrpc: "2.0", id };
  try {
    if (!METHODS[method]) throw new Error(`méthode inconnue : ${method}`);
    reply.result = METHODS[method](params ?? {});
  } catch (error) {
    reply.error = { code: -32601, message: error.message };
  }
  process.stdout.write(`${JSON.stringify(reply)}\n`);
});
