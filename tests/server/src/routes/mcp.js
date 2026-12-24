// MCP en HTTP streamable (plan 51).
import { randomUUID } from "node:crypto";
import { StreamableHTTPServerTransport } from "@modelcontextprotocol/sdk/server/streamableHttp.js";
import { mcpServer } from "../../mcp/server.js";
import { sendError } from "../http.js";

export function mcpRoutes(router) {
  const sessions = new Map();

  async function handle({ req, res, body }) {
    const id = req.headers["mcp-session-id"];
    let transport = sessions.get(id);
    if (id && !transport) return sendError(res, 404, "mcp-session", "session inconnue");
    if (!transport) {
      transport = new StreamableHTTPServerTransport({
        sessionIdGenerator: randomUUID,
        onsessioninitialized: (session) => sessions.set(session, transport),
        onsessionclosed: (session) => sessions.delete(session),
      });
      await mcpServer().connect(transport);
    }
    await transport.handleRequest(req, res, body.length ? JSON.parse(body) : undefined);
  }

  const secured = (ctx) =>
    ctx.req.headers.authorization === "Bearer test"
      ? handle(ctx)
      : sendError(ctx.res, 401, "unauthorized", "jeton attendu", { "www-authenticate": "Bearer" });

  for (const method of ["POST", "GET", "DELETE"]) {
    router.add(method, "/mcp", "Serveur MCP, avec session", handle);
    router.add(method, "/mcp/secure", "Comme /mcp, avec `Authorization: Bearer test`", secured);
  }
  router.add("GET", "/mcp/sessions", "Nombre de sessions MCP ouvertes", ({ res }) =>
    res.writeHead(200, { "content-type": "application/json" }).end(`{"count":${sessions.size}}`),
  );
}
