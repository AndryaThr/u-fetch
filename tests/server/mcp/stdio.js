// Serveur MCP factice en stdio : `node tests/server/mcp/stdio.js`.
import { StdioServerTransport } from "@modelcontextprotocol/sdk/server/stdio.js";
import { mcpServer } from "./server.js";

if (process.argv.includes("--exit")) {
  console.error("configuration absente");
  process.exit(3);
}
console.error("prêt");
await mcpServer().connect(new StdioServerTransport());
