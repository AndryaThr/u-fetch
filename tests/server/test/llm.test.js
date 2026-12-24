import assert from "node:assert/strict";
import { test } from "node:test";
import { useServer } from "./helpers.js";

const ctx = useServer();
const messages = [{ role: "user", content: "un deux trois" }];
const tools = [{ type: "function", function: { name: "meteo" } }];

const post = (path, body, headers) =>
  ctx.fetch(path, {
    method: "POST",
    headers: { "content-type": "application/json", ...headers },
    body: JSON.stringify({ model: "m", messages, ...body }),
  });
const events = (text) => [...text.matchAll(/^data: (\{.*)$/gm)].map(([, data]) => JSON.parse(data));

const OPENAI = "/llm/openai/v1/chat/completions";
const KEY = { authorization: "Bearer test" };

test("openai : texte et tokens, en flux ou non", async () => {
  const whole = await (await post(OPENAI, {}, KEY)).json();
  assert.equal(whole.choices[0].message.content, "Reçu : un deux trois");
  assert.deepEqual(whole.usage, { prompt_tokens: 3, completion_tokens: 5, total_tokens: 8 });

  const body = { stream: true, stream_options: { include_usage: true } };
  const text = await (await post(OPENAI, body, KEY)).text();
  assert.match(text, /data: \[DONE\]\n\n$/);
  const chunks = events(text);
  const joined = chunks.map((c) => c.choices[0]?.delta.content ?? "").join("");
  assert.equal(joined, whole.choices[0].message.content);
  assert.deepEqual(chunks.at(-1).usage, whole.usage);
});

test("openai : outil simulé, puis son résultat ; clé refusée", async () => {
  const text = await (await post(OPENAI, { stream: true, tools }, KEY)).text();
  const parts = events(text).flatMap((c) => c.choices[0]?.delta.tool_calls ?? []);
  assert.equal(parts[0].function.name, "meteo");
  assert.deepEqual(JSON.parse(parts.map((p) => p.function.arguments).join("")), {
    query: "un deux trois",
  });
  const after = [...messages, { role: "tool", tool_call_id: "call_1", content: "18" }];
  const reply = await (await post(OPENAI, { tools, messages: after }, KEY)).json();
  assert.equal(reply.choices[0].message.content, "Résultat : 18");
  assert.equal((await post(OPENAI, {}, { authorization: "Bearer invalid" })).status, 401);
  assert.equal((await post(OPENAI, { messages: [] }, KEY)).status, 400);
});

test("anthropic : en-têtes exigés, flux typé", async () => {
  const path = "/llm/anthropic/v1/messages";
  const headers = { "x-api-key": "test", "anthropic-version": "2026-10-21" };
  assert.equal((await post(path, {})).status, 401);
  assert.equal((await post(path, {}, headers)).status, 400);
  assert.equal((await post(path, { max_tokens: 9, temperature: 1 }, headers)).status, 400);

  const body = { max_tokens: 9, stream: true, system: "Sois bref" };
  const chunks = events(await (await post(path, body, headers)).text());
  assert.equal(chunks[0].message.usage.input_tokens, 5);
  assert.equal(chunks.map((c) => c.delta?.text ?? "").join(""), "Reçu : un deux trois");
  assert.equal(chunks.at(-2).usage.output_tokens, 5);

  const called = await (
    await post(path, { max_tokens: 9, tools: [{ name: "meteo" }] }, headers)
  ).json();
  assert.equal(called.stop_reason, "tool_use");
  assert.equal(called.content[0].input.query, "un deux trois");
});

test("ollama : une ligne JSON par morceau", async () => {
  const text = await (await post("/llm/ollama/api/chat", {})).text();
  const lines = text
    .trim()
    .split("\n")
    .map((line) => JSON.parse(line));
  assert.equal(lines.map((l) => l.message.content).join(""), "Reçu : un deux trois");
  assert.equal(lines.at(-1).eval_count, 5);
});
