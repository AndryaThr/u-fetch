// LLM factice (plan 50) : réponses déterministes, un token par mot.
import { badRequest, HttpError, sendJson, sleep } from "../http.js";

const words = (text) => text.split(/(?<=\s)(?=\S)/).filter(Boolean);
const count = (text) => text.split(/\s+/).filter(Boolean).length;

/** Texte d'un contenu : chaîne, ou blocs (`text`, `tool_result`). */
function textOf(content) {
  if (typeof content === "string") return content;
  if (!Array.isArray(content)) return "";
  return content.map((part) => part.text ?? textOf(part.content)).join(" ");
}

function parse(ctx) {
  let body;
  try {
    body = JSON.parse(ctx.body.toString());
  } catch {
    throw badRequest("le body doit être du JSON");
  }
  if (!body.model) throw badRequest("model est obligatoire");
  if (!Array.isArray(body.messages) || body.messages.length === 0) {
    throw badRequest("messages est obligatoire");
  }
  return body;
}

/**
 * Réponse à la conversation : le premier outil proposé est appelé une fois, puis
 * son résultat est cité ; sans outil, le dernier message est répété.
 */
function answer(body, system) {
  const last = body.messages.at(-1);
  const said = textOf(last.content);
  const input = [system, ...body.messages.map((m) => textOf(m.content))].reduce(
    (sum, text) => sum + count(text),
    0,
  );
  const answered = last.role === "tool" || last.content?.[0]?.type === "tool_result";
  const tool = body.tools?.[0];
  if (tool && !answered) {
    const name = tool.function?.name ?? tool.name;
    return { input, output: 1, text: "", call: { name, arguments: { query: said } } };
  }
  const text = `${answered ? "Résultat" : "Reçu"} : ${said}`;
  return { input, output: count(text), text };
}

/** Écrit chaque morceau séparé de `?interval=` ms ; faux si le client est parti. */
async function stream(ctx, type, chunks) {
  ctx.res.writeHead(200, { "content-type": type, "cache-control": "no-store" });
  const interval = Number(ctx.url.searchParams.get("interval") ?? 1);
  for (const chunk of chunks) {
    if (ctx.res.destroyed) return;
    ctx.res.write(chunk);
    await sleep(interval, ctx.signal);
  }
  ctx.res.end();
}

function openai(ctx) {
  if (!/^Bearer (?!invalid$).+/.test(ctx.req.headers.authorization ?? "")) {
    throw new HttpError(401, "invalid_api_key", "clé d'API refusée");
  }
  const body = parse(ctx);
  const { input, output, text, call } = answer(body, "");
  const usage = { prompt_tokens: input, completion_tokens: output, total_tokens: input + output };
  const finish_reason = call ? "tool_calls" : "stop";
  const tool_calls = call && [
    {
      id: "call_1",
      type: "function",
      function: { name: call.name, arguments: JSON.stringify(call.arguments) },
    },
  ];
  if (!body.stream) {
    const message = { role: "assistant", content: call ? null : text, tool_calls };
    return sendJson(ctx.res, 200, {
      id: "chatcmpl-1",
      object: "chat.completion",
      model: body.model,
      choices: [{ index: 0, message, finish_reason }],
      usage,
    });
  }
  const chunk = (choices, more = {}) =>
    `data: ${JSON.stringify({ id: "chatcmpl-1", object: "chat.completion.chunk", model: body.model, choices, ...more })}\n\n`;
  const delta = (delta, finish_reason = null) => chunk([{ index: 0, delta, finish_reason }]);
  const chunks = [delta({ role: "assistant", content: "" })];
  if (call) {
    const { name, arguments: args } = tool_calls[0].function;
    const middle = Math.ceil(args.length / 2);
    chunks.push(
      delta({ tool_calls: [{ ...tool_calls[0], index: 0, function: { name, arguments: "" } }] }),
      ...[args.slice(0, middle), args.slice(middle)].map((part) =>
        delta({ tool_calls: [{ index: 0, function: { arguments: part } }] }),
      ),
    );
  }
  chunks.push(...words(text).map((content) => delta({ content })), delta({}, finish_reason));
  if (body.stream_options?.include_usage) chunks.push(chunk([], { usage }));
  return stream(ctx, "text/event-stream", [...chunks, "data: [DONE]\n\n"]);
}

function anthropic(ctx) {
  const { "x-api-key": key, "anthropic-version": version } = ctx.req.headers;
  const refuse = (status, type, message) =>
    sendJson(ctx.res, status, { type: "error", error: { type, message } });
  if (!key || key === "invalid") return refuse(401, "authentication_error", "clé d'API refusée");
  if (!version) return refuse(400, "invalid_request_error", "anthropic-version est obligatoire");
  const body = parse(ctx);
  if (!body.max_tokens) return refuse(400, "invalid_request_error", "max_tokens est obligatoire");
  if (version >= "2026-10-21" && ["temperature", "top_p", "top_k"].some((k) => k in body)) {
    return refuse(400, "invalid_request_error", "réglage d'échantillonnage refusé");
  }
  const { input, output, text, call } = answer(body, textOf(body.system));
  const stop_reason = call ? "tool_use" : "end_turn";
  const block = call
    ? { type: "tool_use", id: "toolu_1", name: call.name, input: call.arguments }
    : { type: "text", text };
  const message = { id: "msg_1", type: "message", role: "assistant", model: body.model };
  if (!body.stream) {
    return sendJson(ctx.res, 200, {
      ...message,
      content: [block],
      stop_reason,
      stop_sequence: null,
      usage: { input_tokens: input, output_tokens: output },
    });
  }
  const event = (type, data) => `event: ${type}\ndata: ${JSON.stringify({ type, ...data })}\n\n`;
  const deltas = call
    ? words(JSON.stringify(call.arguments)).map((partial_json) => ({
        type: "input_json_delta",
        partial_json,
      }))
    : words(text).map((part) => ({ type: "text_delta", text: part }));
  return stream(ctx, "text/event-stream", [
    event("message_start", {
      message: {
        ...message,
        content: [],
        stop_reason: null,
        usage: { input_tokens: input, output_tokens: 1 },
      },
    }),
    event("content_block_start", {
      index: 0,
      content_block: call ? { ...block, input: {} } : { type: "text", text: "" },
    }),
    event("ping", {}),
    ...deltas.map((delta) => event("content_block_delta", { index: 0, delta })),
    event("content_block_stop", { index: 0 }),
    event("message_delta", { delta: { stop_reason }, usage: { output_tokens: output } }),
    event("message_stop", {}),
  ]);
}

function ollama(ctx) {
  const body = parse(ctx);
  const { input, output, text, call } = answer(body, "");
  const line = (message, more = { done: false }) => ({
    model: body.model,
    message: { role: "assistant", content: "", ...message },
    ...more,
  });
  const tool_calls = call && [{ function: call }];
  const end = { done: true, done_reason: "stop", prompt_eval_count: input, eval_count: output };
  if (body.stream === false) {
    return sendJson(ctx.res, 200, line({ content: text, tool_calls }, end));
  }
  const lines = [
    ...words(text).map((content) => line({ content })),
    line({ tool_calls }),
    line({}, end),
  ];
  return stream(
    ctx,
    "application/x-ndjson",
    lines.map((value) => `${JSON.stringify(value)}\n`),
  );
}

export function llmRoutes(router) {
  const about = "LLM factice, un token par mot ; ?interval= entre deux morceaux";
  router.add("POST", "/llm/openai/v1/chat/completions", `${about} (OpenAI)`, openai);
  router.add("POST", "/llm/anthropic/v1/messages", `${about} (Anthropic)`, anthropic);
  router.add(
    "POST",
    "/llm/ollama/api/chat",
    `${about} (Ollama, une ligne JSON par morceau)`,
    ollama,
  );
}
