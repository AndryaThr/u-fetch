# 51 : Client MCP

**Phase** P3 · **Statut** fait (Windows ; Linux à vérifier) · **Dépend de** 41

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
- [x] Listing et appel des trois types d'éléments contre le serveur factice, dans les deux transports. *(`crates/uf-core/tests/mcp.rs`)*
- [x] Aucun processus stdio orphelin après fermeture. *(Windows : serveur et processus qu'il a lancé, à la déconnexion et à la fermeture du moteur ; Linux à vérifier)*

## Réalisé
- `crates/uf-exec/src/realtime/mcp.rs` : une connexion MCP est une session du moteur temps réel (plan 41). Journal, archive, export, étapes et ligne de commande viennent avec elle.
- `rmcp` tient le protocole : version, `initialize` ou `server/discover`, session HTTP, reprise, annulation. Les octets passent par nous : le journal montre les messages tels qu'ils ont circulé, et HTTP garde l'auth, le proxy et les certificats du moteur (plan 13).
- stdio : processus lancé dans le dossier de la collection, sans fenêtre, sortie d'erreur au journal ; tué avec ses descendants (Job Object sous Windows, groupe de processus et `PR_SET_PDEATHSIG` sous Linux).
- UI : `packages/ui/src/mcp/`, éléments du serveur lus à l'ouverture, formulaire tiré du JSON Schema (`settings/settings.ts`, comme les paramètres), éditeur JSON complété pour le reste.
- Automatisations : étape `mcp:`, action `call`. `ufetch run` et `ufetch send` jouent les appels enregistrés l'un après l'autre.
- Backend : `tests/server/mcp/`, en stdio et sur `/mcp`.

## Décisions et écarts
- Le fichier choisit le programme à lancer : en stdio, la collection doit être approuvée, comme pour les scripts.
- `protocolVersion` absent : la version la plus récente est essayée, puis celles à `initialize`. Avec `2026-07-28`, pas d'`initialize`. Cette version n'a pas encore été essayée contre un serveur : le SDK du serveur factice s'arrête à `2025-11-25`.
- Aucune capacité facultative annoncée : ni `sampling`, ni `elicitation`, ni `roots`. Une demande du serveur se lit au journal, sans réponse de l'utilisateur.
- Une étape rend le `result` de l'appel s'il est seul, sinon la liste. Une erreur JSON-RPC reste sous la clé `error` et ne fait pas échouer l'étape : c'est à `expect` de le dire.
- Pas de reconnexion automatique, ni de rejeu d'une session archivée, ni de génération de code.
- Les arguments de type liste s'écrivent en JSON, pas dans le formulaire.
- Windows : un descendant lancé avant que le Job Object soit posé, quelques microsecondes après le départ, y échapperait.
- UI vérifiée dans jsdom, pas encore dans l'application lancée.
