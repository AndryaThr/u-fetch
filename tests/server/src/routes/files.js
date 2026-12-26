import { badRequest, intParam, sleep, write } from "../http.js";

const BLOCK = 64 * 1024;
const MAX = 8 * 1024 ** 3;
const MODIFIED = "Thu, 01 Jan 2026 00:00:00 GMT";

/** Octets `[start, end)` d'un fichier dont chaque bloc de 64 Ko porte son numéro. */
export function piece(start, end) {
  const out = Buffer.alloc(end - start, 0x2e);
  const mark = Buffer.alloc(8);
  for (let n = Math.floor(start / BLOCK); n * BLOCK < end; n++) {
    mark.writeUInt32BE(n, 0);
    mark.writeUInt32BE(~n >>> 0, 4);
    for (let i = 0; i < 8; i++) {
      const at = n * BLOCK + i - start;
      if (at >= 0 && at < out.length) out[at] = mark[i];
    }
  }
  return out;
}

export function filesRoutes(router) {
  router
    .add(
      "GET",
      "/file/:size",
      "Fichier de :size octets (≤ 8 Go) ; ?length=0, ?rate= octets/s, ?cut= octets, ?ranges=0, ?name=",
      async (ctx) => {
        const { req, res, url, signal } = ctx;
        const q = url.searchParams;
        const size = intParam("size", ctx.params.size, 0, MAX);
        const get = (name, fallback, max) =>
          q.has(name) ? intParam(name, q.get(name), 0, max) : fallback;
        const rate = get("rate", 0, 1024 ** 3);
        const known = get("length", 1, 1) === 1;
        const ranges = get("ranges", 1, 1) === 1;
        const etag = `"file-${size}"`;
        const headers = {
          "content-type": q.get("type") ?? "application/octet-stream",
          "content-disposition": `attachment; filename="${(q.get("name") ?? "file.bin").replace(/["\\\r\n]/g, "")}"`,
          "last-modified": MODIFIED,
        };
        if (ranges) Object.assign(headers, { etag, "accept-ranges": "bytes" });
        let start = 0;
        let status = 200;
        const range = /^bytes=(\d+)-$/.exec(req.headers.range ?? "");
        const same = req.headers["if-range"] ?? etag;
        if (ranges && range && (same === etag || same === MODIFIED)) {
          start = Number(range[1]);
          if (start >= size)
            return res.writeHead(416, { "content-range": `bytes */${size}` }).end();
          status = 206;
          headers["content-range"] = `bytes ${start}-${size - 1}/${size}`;
        }
        if (known) headers["content-length"] = size - start;
        res.writeHead(status, headers);
        // Coupure : la première fois seulement, la reprise va au bout.
        const cut = q.has("cut") && status === 200 ? get("cut", 0, MAX) : null;
        const end = cut === null ? size : Math.min(cut, size);
        const step = rate > 0 ? Math.max(1, Math.round(rate / 10)) : 1024 * 1024;
        for (let at = start; at < end; at += step) {
          if (!(await write(res, piece(at, Math.min(at + step, end))))) return;
          if (rate > 0) await sleep(100, signal);
          if (signal.aborted) return;
        }
        if (cut === null) res.end();
        else setTimeout(() => res.destroy(), 50);
      },
    )
    .add(
      "GET",
      "/endless",
      "Texte sans fin, une ligne toutes les ?every= ms (≥ 10) ; ?type= son Content-Type",
      async (ctx) => {
        const every = Number(ctx.url.searchParams.get("every") ?? 200);
        if (!(every >= 10 && every <= 10_000)) throw badRequest("every : de 10 à 10000");
        const type = ctx.url.searchParams.get("type") ?? "text/plain; charset=utf-8";
        ctx.res.writeHead(200, { "content-type": type });
        for (let n = 1; !ctx.signal.aborted; n++) {
          const line = type.includes("json") ? JSON.stringify({ n }) : `ligne ${n}, été`;
          if (!(await write(ctx.res, `${line}\n`))) return;
          await sleep(every, ctx.signal);
        }
      },
    );
}
