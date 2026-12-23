// Server-Sent Events (plan 43).
import { sleep } from "../http.js";

const LLM_TEXT = ["Bon", "jour", ", ", "je suis ", "un flux", " assemblé", " 🎉", "."];

function open(ctx) {
  ctx.res.writeHead(200, { "content-type": "text/event-stream", "cache-control": "no-store" });
  const number = (name, fallback) => {
    const value = ctx.url.searchParams.get(name);
    return value === null ? fallback : Number(value);
  };
  return { write: (text) => ctx.res.write(text), number };
}

/** Numérote de `Last-Event-ID` + 1 à `count` ; `dropAfter` coupe après N événements. */
async function numbered(ctx, data) {
  const { write, number } = open(ctx);
  const [count, dropAfter] = [number("count", 5), number("dropAfter", 0)];
  const first = Number(ctx.req.headers["last-event-id"] || 0) + 1;
  write(`: bienvenue\nretry: ${number("retry", 50)}\n\n`);
  for (let id = first; id <= count; id++) {
    write(`id: ${id}\ndata: ${JSON.stringify(data(id))}\n\n`);
    if (dropAfter && id - first + 1 >= dropAfter && id < count) {
      await sleep(5);
      return ctx.res.destroy();
    }
    await sleep(number("interval", 5), ctx.signal);
  }
  write("event: end\ndata: fini\n\n");
  ctx.res.end();
}

export function sseRoutes(router) {
  router.add(
    "GET",
    "/sse",
    "Événements numérotés ; ?count=, ?dropAfter=, ?retry=, Last-Event-ID",
    (ctx) => numbered(ctx, (n) => ({ n })),
  );
  router.add("POST", "/sse/post", "Comme /sse, avec le body reçu dans chaque événement", (ctx) =>
    numbered(ctx, (n) => ({ n, body: ctx.body.toString() })),
  );
  router.add(
    "GET",
    "/sse/typed",
    "Événements de plusieurs types, données multilignes, CR et CRLF",
    (ctx) => {
      const { write } = open(ctx);
      write('\uFEFFevent: order.created\ndata: {"id":1}\n\n');
      write(": heartbeat\r\nevent: order.paid\r\ndata: ligne 1\r\ndata: ligne 2\r\n\r\n");
      write("event: ignored\rdata: x\r\rdata:sans espace\n\n");
      ctx.res.end();
    },
  );
  router.add("POST", "/sse/llm", "Fragments façon OpenAI puis [DONE]", llm);
  router.add("GET", "/sse/llm", "Fragments façon OpenAI puis [DONE]", llm);
}

async function llm(ctx) {
  const { write } = open(ctx);
  for (const content of LLM_TEXT) {
    write(`data: ${JSON.stringify({ choices: [{ index: 0, delta: { content } }] })}\n\n`);
    await sleep(2, ctx.signal);
  }
  write("data: [DONE]\n\n");
  ctx.res.end();
}
