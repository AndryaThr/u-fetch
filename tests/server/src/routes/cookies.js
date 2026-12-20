import { sendJson } from "../http.js";

function parseCookies(header = "") {
  const out = {};
  for (const part of header.split(";")) {
    const at = part.indexOf("=");
    if (at > 0) out[part.slice(0, at).trim()] = part.slice(at + 1).trim();
  }
  return out;
}

/** Routes cookies : poser, lire et expirer (plan 19). */
export function cookiesRoutes(router) {
  router
    .add("GET", "/cookies", "Cookies reçus", (ctx) =>
      sendJson(ctx.res, 200, { cookies: parseCookies(ctx.req.headers.cookie) }),
    )
    .add(
      "GET",
      "/cookies/set",
      "?nom=valeur : pose le cookie puis redirige vers /cookies",
      (ctx) => {
        const headers = { location: "/cookies", "content-length": 0 };
        const expires = ctx.url.searchParams.get("expires");
        const cookies = [...ctx.url.searchParams.entries()]
          .filter(
            ([name]) =>
              name !== "expires" && name !== "path" && name !== "secure" && name !== "httpOnly",
          )
          .map(([name, value]) => {
            let line = `${name}=${encodeURIComponent(value)}; Path=${ctx.url.searchParams.get("path") ?? "/"}`;
            if (expires) line += `; Max-Age=${expires}`;
            if (ctx.url.searchParams.has("secure")) line += "; Secure";
            if (ctx.url.searchParams.has("httpOnly")) line += "; HttpOnly";
            return line;
          });
        if (cookies.length > 0) headers["set-cookie"] = cookies;
        ctx.res.writeHead(302, headers).end();
      },
    )
    .add("GET", "/cookies/delete", "?nom : expire le cookie puis redirige vers /cookies", (ctx) => {
      const name = ctx.url.searchParams.get("name") ?? ctx.url.searchParams.get("k") ?? "";
      ctx.res
        .writeHead(302, {
          location: "/cookies",
          "set-cookie": `${name}=; Path=/; Max-Age=0`,
          "content-length": 0,
        })
        .end();
    });
}
