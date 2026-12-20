# 51 : Client MCP

**Phase** P3 · **Statut** à faire · **Dépend de** 41

## But
Tester un serveur MCP comme une API : stdio ou HTTP streamable ; lister et appeler tools, resources, prompts.

## Format `*.mcp.yaml`
```yaml
format: 1
id: 01JFT0MCP0000000000000000A
name: Mon serveur MCP
transport: stdio                   # stdio | http
command: node                      # stdio
args: ["server.js"]
env: [ { name: API_KEY, value: "{{apiKey}}" } ]
url: "{{mcpUrl}}"                  # http
headers: []
auth: { type: inherit }
protocolVersion: "2025-06-18"      # version visée, négociée à l'initialisation
calls:                             # appels enregistrés
  - { name: météo, kind: tool, target: get_weather, arguments: '{ "city": "Paris" }' }
```
`record!` `McpRequest`, `Kind::Mcp`, corpus, schéma.

## À construire
- `crates/uf-exec/src/mcp_client.rs` : SDK officiel `rmcp` (client) ; transports stdio (processus enfant) et HTTP streamable (moteur HTTP du plan 13 si possible pour l'auth/proxy, sinon client de `rmcp`).
- `initialize`, `tools/list`, `resources/list`, `prompts/list` (schémas affichés) ; `tools/call` avec formulaire généré depuis le JSON Schema (même générateur que l'écran des paramètres, plan 09) ; `resources/read` ; `prompts/get`.
- Journal JSON-RPC du plan 41, corrélation automatique.
- Étapes `mcp:` dans les automatisations ; tests sur les résultats.
- Processus stdio : lancé seulement sur action de l'utilisateur ; arrêté à la fermeture de la session et de l'app (Windows : Job Object ; Linux : `prctl(PR_SET_PDEATHSIG)` ou groupe de processus).

## Backend de test (`tests/server/mcp/`)
Serveur MCP factice (tools, resources, prompts), lançable en stdio (`node tests/server/mcp/stdio.js`) et en HTTP streamable (route `/mcp` du backend). Paquet `@modelcontextprotocol/sdk` autorisé. Tests `node:test`.

## Critères d'acceptation
- [ ] Listing et appel des trois types d'éléments contre le serveur factice, dans les deux transports.
- [ ] Aucun processus stdio orphelin après fermeture.
