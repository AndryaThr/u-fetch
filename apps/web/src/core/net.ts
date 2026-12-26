import { give, type Exports, type NetCall, type Relay } from "./shared";

/** Nouvelles d'un `fetch`, et réponses du module (`uf-exec/src/web.rs`). */
const HEAD = 0;
const CHUNK = 1;
const END = 2;
const PAUSED = 1;
const OVER = 2;

const OPEN = 0;
const TEXT = 1;
const BINARY = 2;
const CLOSED = 3;

interface Head {
  method: string;
  url: string;
  headers: [string, string][];
  body: boolean;
  follow: boolean;
  timeout: number | null;
  /** Le délai ne compte, après les en-têtes, que le temps sans donnée. */
  idle: boolean;
}

/** Temps accordé à un envoi ; une réception en pause ne le consomme pas. */
class Clock {
  expired = false;
  #left: number;
  #since = performance.now();
  #timer: ReturnType<typeof setTimeout> | undefined;

  constructor(
    readonly head: Pick<Head, "timeout" | "idle">,
    readonly stop: AbortController,
  ) {
    this.#left = head.timeout ?? 0;
    this.go();
  }

  go() {
    this.pause();
    if (!this.head.timeout) return;
    this.#since = performance.now();
    this.#timer = setTimeout(() => {
      this.expired = true;
      this.stop.abort();
    }, this.#left);
  }

  pause() {
    if (this.#timer === undefined) return;
    clearTimeout(this.#timer);
    this.#timer = undefined;
    this.#left = Math.max(0, this.#left - (performance.now() - this.#since));
  }

  /** Le serveur a répondu quelque chose. */
  alive() {
    if (this.head.idle) this.#left = this.head.timeout ?? 0;
    if (this.head.idle || this.#timer === undefined) this.go();
  }
}

const encoder = new TextEncoder();

/** Réponse du relais (`uf-agent/src/relay.rs`), dans un en-tête en base64. */
interface Relayed {
  status: number;
  reason: string;
  headers: [string, string][];
  url: string;
  redirected: boolean;
}

/** Échec déjà décrit par une `CoreError`. */
class Refused extends Error {
  constructor(
    readonly code: string,
    readonly args: Record<string, string>,
  ) {
    super(code);
  }
}

const toBase64 = (value: unknown) =>
  btoa(String.fromCharCode(...encoder.encode(JSON.stringify(value))));

function fromBase64(response: Response, name: string): unknown {
  const text = response.headers.get(name);
  if (text === null) return null;
  const bytes = Uint8Array.from(atob(text), (char) => char.charCodeAt(0));
  return JSON.parse(new TextDecoder().decode(bytes));
}

/** Une API de cet ordinateur est hors de portée du relais. */
const isLocal = (url: string) =>
  URL.canParse(url) &&
  /^(localhost|.+\.localhost|127\.[\d.]+|\[::1\])$/.test(new URL(url).hostname);

/** Envoie par le relais ; rend la réponse de l'API, son body encore à lire. */
async function throughRelay(
  relay: Relay,
  head: Head,
  body: Uint8Array<ArrayBuffer>,
  signal: AbortSignal,
) {
  let response: Response;
  try {
    response = await fetch(`${relay.url}/api/relay`, {
      method: "POST",
      headers: {
        Authorization: `Bearer ${relay.token}`,
        "Content-Type": "application/octet-stream",
        "X-Ufetch-Request": toBase64(head),
      },
      body,
      credentials: "omit",
      cache: "no-store",
      referrerPolicy: "no-referrer",
      signal,
    });
  } catch (error) {
    if (signal.aborted) throw error;
    throw new Refused("relay-lost", { url: relay.url });
  }
  const failure = fromBase64(response, "X-Ufetch-Error") as Refused | null;
  if (failure) throw new Refused(failure.code, failure.args);
  const answer = fromBase64(response, "X-Ufetch-Response") as Relayed | null;
  if (!answer) throw new Refused("relay-lost", { url: relay.url });
  return { ...answer, response };
}

/** Réseau du cœur : `fetch` et `WebSocket`, depuis le worker qui l'a démarré. */
export function network(
  memory: WebAssembly.Memory,
  exports: () => Exports,
  relay: Relay | null,
  /** Un envoi direct a échoué comme échoue un refus CORS. */
  blocked: () => void,
) {
  const fetches = new Map<number, { stop: AbortController; resume: () => void }>();
  const sockets = new Map<number, WebSocket>();

  const fetched = (call: number, kind: number, data: Uint8Array) =>
    exports().uf_fetch_event(call, kind, ...give(memory, exports(), data));
  const json = (value: unknown) => encoder.encode(JSON.stringify(value));
  const signal = (call: number, kind: number, data: Uint8Array, code = 0) =>
    exports().uf_socket_event(call, kind, code, ...give(memory, exports(), data));

  /** Rend une réponse au cœur, au rythme où il la prend. */
  async function receive(
    call: number,
    { status, reason, headers, url, redirected }: Relayed,
    response: Response,
    start: number,
    paused: (resume: () => void) => void,
    clock: Clock,
  ) {
    const first = performance.now() - start;
    clock.alive();
    if (fetched(call, HEAD, json({ status, reason, headers })) === OVER) return;
    for await (const chunk of chunks(response)) {
      let state = fetched(call, CHUNK, chunk);
      while (state === PAUSED) {
        clock.pause();
        await new Promise<void>(paused);
        state = fetched(call, CHUNK, chunk);
      }
      clock.alive();
      if (state === OVER) return;
    }
    fetched(call, END, json({ url, redirected, timings: timings(response.url, start, first) }));
  }

  async function send(call: number, head: Head, body: Uint8Array<ArrayBuffer>) {
    const stop = new AbortController();
    let resume = () => {};
    fetches.set(call, { stop, resume: () => resume() });
    const clock = new Clock(head, stop);
    let answered = false;
    const start = performance.now();
    try {
      if (relay && !isLocal(head.url)) {
        const { response, ...answer } = await throughRelay(relay, head, body, stop.signal);
        answered = true;
        await receive(call, answer, response, start, (next) => (resume = next), clock);
        return;
      }
      const response = await fetch(head.url, {
        method: head.method,
        headers: head.headers,
        body: head.body ? body : undefined,
        redirect: head.follow ? "follow" : "manual",
        credentials: "omit",
        cache: "no-store",
        referrerPolicy: "no-referrer",
        signal: stop.signal,
      });
      if (response.type === "opaqueredirect") {
        fetched(call, END, json({ code: "browser-redirect", args: { url: head.url } }));
        return;
      }
      const answer = {
        status: response.status,
        reason: response.statusText,
        headers: [...response.headers] as [string, string][],
        url: response.url,
        redirected: response.redirected,
      };
      answered = true;
      await receive(call, answer, response, start, (next) => (resume = next), clock);
    } catch (error) {
      let failure: { code: string; args: Record<string, string> };
      if (clock.expired) failure = { code: "http-timeout", args: {} };
      else if (error instanceof Refused) failure = { code: error.code, args: error.args };
      else if (answered) failure = { code: "http-interrupted", args: {} };
      else if (error instanceof TypeError && /fetch|network|load failed/i.test(error.message)) {
        // Le navigateur ne distingue pas un refus CORS d'un serveur injoignable.
        failure = { code: "browser-blocked", args: { url: head.url } };
        blocked();
      } else failure = { code: "http-failed", args: { message: String(error) } };
      fetched(call, END, json(failure));
    } finally {
      clock.pause();
      fetches.delete(call);
    }
  }

  function open(call: number, [url, protocols]: [string, string[]]) {
    let socket: WebSocket;
    try {
      socket = new WebSocket(url, protocols);
    } catch {
      signal(call, CLOSED, encoder.encode(""), 1006);
      return;
    }
    socket.binaryType = "arraybuffer";
    socket.onopen = () => signal(call, OPEN, encoder.encode(socket.protocol));
    socket.onmessage = ({ data }: MessageEvent<string | ArrayBuffer>) =>
      typeof data === "string"
        ? signal(call, TEXT, encoder.encode(data))
        : signal(call, BINARY, new Uint8Array(data));
    socket.onclose = (event) => {
      sockets.delete(call);
      signal(call, CLOSED, encoder.encode(event.reason), event.code);
    };
    sockets.set(call, socket);
  }

  return (request: NetCall) => {
    const { call } = request;
    switch (request.net) {
      case "fetch":
        void send(call, JSON.parse(request.head) as Head, request.body);
        break;
      case "resume":
        fetches.get(call)?.resume();
        break;
      case "abort":
        fetches.get(call)?.stop.abort();
        // En pause, la lecture n'écoute que la reprise.
        fetches.get(call)?.resume();
        break;
      case "open":
        open(call, JSON.parse(request.options) as [string, string[]]);
        break;
      case "send": {
        const socket = sockets.get(call);
        if (socket?.readyState !== WebSocket.OPEN) break;
        socket.send(request.binary ? request.data : new TextDecoder().decode(request.data));
        break;
      }
      case "close": {
        // Un navigateur n'accepte que 1000 et les codes applicatifs.
        const own = request.code === 1000 || (request.code >= 3000 && request.code < 5000);
        const socket = sockets.get(call);
        if (own) socket?.close(request.code, request.reason);
        else socket?.close();
        break;
      }
    }
  };
}

async function* chunks(response: Response) {
  const reader = response.body?.getReader();
  if (!reader) return;
  try {
    for (;;) {
      const { done, value } = await reader.read();
      if (done) return;
      yield value;
    }
  } finally {
    void reader.cancel().catch(() => {});
  }
}

/** Détail donné par le serveur (`Timing-Allow-Origin`) ; sinon, nos deux mesures. */
function timings(url: string, start: number, first: number) {
  const total = performance.now() - start;
  const entry = performance.getEntriesByName(url, "resource").at(-1) as
    PerformanceResourceTiming | undefined;
  performance.clearResourceTimings();
  if (!entry?.requestStart)
    return {
      namelookup: 0,
      connect: 0,
      appconnect: 0,
      pretransfer: 0,
      starttransfer: first,
      total,
    };
  const since = (at: number) => Math.max(0, at - entry.startTime);
  return {
    namelookup: since(entry.domainLookupEnd),
    connect: since(entry.connectEnd),
    appconnect: entry.secureConnectionStart ? since(entry.connectEnd) : 0,
    pretransfer: since(entry.requestStart),
    starttransfer: since(entry.responseStart),
    total: since(entry.responseEnd),
  };
}
