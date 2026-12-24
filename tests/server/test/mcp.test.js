import assert from "node:assert/strict";
import { test } from "node:test";
import { fileURLToPath } from "node:url";
import { Client } from "@modelcontextprotocol/sdk/client/index.js";
import { StdioClientTransport } from "@modelcontextprotocol/sdk/client/stdio.js";
import { StreamableHTTPClientTransport } from "@modelcontextprotocol/sdk/client/streamableHttp.js";
import { useServer } from "./helpers.js";

const ctx = useServer();

async function explore(transport) {
  const client = new Client({ name: "test", version: "1" });
  await client.connect(transport);
  const { tools } = await client.listTools();
  assert.deepEqual(
    tools.map((tool) => tool.name),
    ["get_weather", "fail", "slow", "env", "spawn"],
  );
  const weather = await client.callTool({ name: "get_weather", arguments: { city: "Paris" } });
  assert.deepEqual(weather.structuredContent, { city: "Paris", temperature: 20 });
  assert.equal((await client.callTool({ name: "fail" })).isError, true);
  const { contents } = await client.readResource({ uri: "test://articles/7" });
  assert.equal(contents[0].text, "Article 7");
  const { messages } = await client.getPrompt({ name: "saluer", arguments: { nom: "Ada" } });
  assert.equal(messages[0].content.text, "Salue Ada.");
  return client;
}

test("stdio", async () => {
  const script = fileURLToPath(new URL("../mcp/stdio.js", import.meta.url));
  const transport = new StdioClientTransport({
    command: process.execPath,
    args: [script],
    stderr: "ignore",
  });
  await (await explore(transport)).close();
});

test("HTTP streamable : session ouverte puis fermée", async () => {
  const transport = new StreamableHTTPClientTransport(new URL(`${ctx.url}/mcp`));
  const client = await explore(transport);
  const count = async () => (await (await ctx.fetch("/mcp/sessions")).json()).count;
  assert.equal(await count(), 1);
  await transport.terminateSession();
  await client.close();
  assert.equal(await count(), 0);
});

test("HTTP : jeton exigé, session inconnue", async () => {
  assert.equal((await ctx.fetch("/mcp/secure", { method: "POST", body: "{}" })).status, 401);
  const headers = { "mcp-session-id": "absente" };
  assert.equal((await ctx.fetch("/mcp", { method: "POST", body: "{}", headers })).status, 404);
});
