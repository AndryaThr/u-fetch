// Spike du plan 02 (gros bodies, uf://, Channel) : page de mesure, chargée
// seulement avec `yarn tauri dev --features spike`. Pas une page de l'app.
import { Channel, invoke } from "@tauri-apps/api/core";

const ITEMS = Number(new URLSearchParams(location.search).get("items") ?? 4_000_000);
const ROW = 18;
const MAX_PX = 8_000_000; // au-delà, les navigateurs plafonnent la hauteur d'un élément
const CHUNK = 256;
const base = navigator.userAgent.includes("Windows") ? "http://uf.localhost" : "uf://localhost";

type Body = {
  id: number;
  bytes: number;
  lines: number;
  generateMs: number;
  indexMs: number;
  indexBytes: number;
};

const scroller = document.getElementById("scroller")!;
const spacer = document.getElementById("spacer")!;
const rows = document.getElementById("rows")!;
const visible = Math.ceil(window.innerHeight / ROW) + 1;
const nodes = Array.from({ length: visible }, () =>
  rows.appendChild(document.createElement("div")),
);
const cache = new Map<number, string[] | Promise<void>>();
const fetchTimes: number[] = [];
let body: Body;

function chunk(n: number): string[] | undefined {
  const hit = cache.get(n);
  if (Array.isArray(hit)) return hit;
  if (!hit) {
    const t0 = performance.now();
    cache.set(
      n,
      fetch(`${base}/lines/${body.id}?start=${n * CHUNK}&count=${CHUNK}`)
        .then((r) => r.json())
        .then((lines: string[]) => {
          fetchTimes.push(performance.now() - t0);
          cache.set(n, lines);
          if (cache.size > 64) cache.delete(cache.keys().next().value!); // mémoire bornée
          render();
        }),
    );
  }
  return undefined;
}

function firstLine(): number {
  const range = spacer.offsetHeight - scroller.clientHeight;
  const ratio = range > 0 ? scroller.scrollTop / range : 0;
  return Math.floor(ratio * Math.max(0, body.lines - visible));
}

function render() {
  const first = firstLine();
  const offset = scroller.scrollTop;
  rows.style.transform = `translateY(${offset}px)`;
  for (let i = 0; i < visible; i++) {
    const line = first + i;
    const lines = chunk(Math.floor(line / CHUNK));
    nodes[i]!.textContent = lines ? (lines[line % CHUNK] ?? "") : "…";
  }
}

const pct = (xs: number[], p: number) =>
  [...xs].sort((a, b) => a - b)[Math.floor((xs.length - 1) * p)] ?? 0;

async function sweep(ms: number): Promise<number[]> {
  const frames: number[] = [];
  const start = performance.now();
  let last = start;
  return new Promise((resolve) => {
    const step = (now: number) => {
      frames.push(now - last);
      last = now;
      const t = (now - start) / ms;
      if (t >= 1) return resolve(frames.slice(1));
      scroller.scrollTop = t * (spacer.offsetHeight - scroller.clientHeight);
      render();
      requestAnimationFrame(step);
    };
    requestAnimationFrame(step);
  });
}

async function main() {
  const rssBefore = await invoke<[number, number]>("spike_rss");
  body = await invoke<Body>("spike_generate_body", { items: ITEMS });
  spacer.style.height = `${Math.min(body.lines * ROW, MAX_PX)}px`;
  scroller.addEventListener("scroll", render);
  render();
  await new Promise((r) => setTimeout(r, 500));

  const rangeStart = performance.now();
  const bytes = await (
    await fetch(`${base}/bytes/${body.id}?offset=${body.bytes - 1000}&len=1000`)
  ).arrayBuffer();
  const rangeMs = performance.now() - rangeStart;

  const frames = await sweep(8000);
  const rssAfter = await invoke<[number, number]>("spike_rss");
  await new Promise((r) => setTimeout(r, 5000)); // le GC de la webview a le temps de passer
  const rssIdle = await invoke<[number, number]>("spike_rss");

  let received = 0;
  const channel = new Channel<number>();
  channel.onmessage = () => received++;
  const streamStart = performance.now();
  await invoke("spike_stream", { count: 100_000, onEvent: channel });
  while (received < 100_000 && performance.now() - streamStart < 10_000)
    await new Promise((r) => setTimeout(r, 5));
  const streamMs = performance.now() - streamStart;

  const report = {
    body,
    rangeRead: { bytes: bytes.byteLength, ms: rangeMs },
    frames: {
      count: frames.length,
      fps: (1000 * frames.length) / frames.reduce((a, b) => a + b, 0),
      p50: pct(frames, 0.5),
      p95: pct(frames, 0.95),
      over33ms: frames.filter((f) => f > 33.4).length,
    },
    fetch: { count: fetchTimes.length, p50: pct(fetchTimes, 0.5), p95: pct(fetchTimes, 0.95) },
    rss: {
      beforeMb: rssBefore.map((x) => x / 1e6),
      afterMb: rssAfter.map((x) => x / 1e6),
      idleMb: rssIdle.map((x) => x / 1e6),
      // [cœur Rust, webview] : delta au repos par rapport à avant le chargement.
      idleDeltaMb: [
        (rssIdle[0] - rssBefore[0]) / 1e6,
        (rssIdle[1] - rssIdle[0] - (rssBefore[1] - rssBefore[0])) / 1e6,
      ],
    },
    channel: { received, ms: streamMs },
  };
  await invoke("spike_report", { report: JSON.stringify(report) });
}

main().catch((e) => invoke("spike_report", { report: JSON.stringify({ error: String(e) }) }));
