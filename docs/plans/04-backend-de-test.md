# 04 : Backend de test (socle)

**Phase** P0 · **Statut** fait · **Dépend de** 01

## But
Serveur Node local (`tests/server/`), cible de tous les tests d'intégration, E2E, compatibilité et banc. Chaque plan ajoute ses routes **dans le même commit**, avec leurs tests.

## Ce qui existe

```
tests/server/
├── package.json        type module, Node ≥ 22, aucune dépendance ; scripts start, dev, test
├── README.md           routes, identifiants, exemples curl, admin
├── src/index.js        lit PORT (défaut 4010), HOST, HTTPS_PORT ; imprime l'URL en 1re ligne
├── src/server.js       createTestServer(options) → { listen, close, state } ; enregistre les routes ; listenTls (h2 + ALPN)
├── src/router.js       Router.add(method, path, description, handler) ; ANY ; :param ; * → params.rest ; describe() pour GET /
├── src/state.js        config, données, journal (≤ 10 000), pannes ; DEFAULT_CONFIG
├── src/http.js         sendJson, sendError, HttpError, badRequest, intParam, prng, sleep, write
├── src/body.js         readBody (≤ 50 Mo), describeBody
├── src/routes/admin.js   /__admin/*
├── src/routes/basics.js  /, /health, /anything[/*], /status/:code, /delay/:ms, /bytes/:n, /json/large
├── src/routes/faults.js  parseFault, takeFault
├── certs/              CA, serveur (clés de test commitées, gen.sh)
└── test/*.test.js      node:test (helpers.js démarre une instance)
```

- Handler : `(ctx) => …` avec `ctx.req`, `ctx.res`, `ctx.url`, `ctx.params`, `ctx.body`. Erreur d'entrée : `throw badRequest("…")` → 400 (jamais 500).
- Nouveau domaine : `src/routes/<domaine>.js` exportant `<domaine>Routes(router, state)`, appelé dans `server.js`, + `test/<domaine>.test.js`.
- Fixture Rust : `uf_testkit::TestServer::start()`, `start_with_env(&[("K","V")])`, `start_https()`, `.url()`, `.https_url()`, `.reset()`, `.admin(method, path, json)`, `uf_testkit::ca_cert()`, `server_dir()`.
- Lancé par `cargo xtask check` : `node --test "tests/server/test/*.test.js"`.

## API d'administration
Jamais soumise aux pannes, latence ni limite de débit.

| Route | Effet |
|---|---|
| `GET/PATCH /__admin/config` | `tokenTtlMs`, `productCount`, `latencyMs`, `failRate` (503), `rateLimit { requests, windowMs }` (429 + `Retry-After`). Clé inconnue ou valeur invalide → 400 |
| `POST /__admin/reset` | Config initiale, données régénérées, jetons, journal et pannes vidés |
| `GET /__admin/log?path=&since=&limit=`, `DELETE /__admin/log` | `seq`, `receivedAt` (ms haute résolution), méthode, chemin, query, headers, body (≤ 64 Ko), statut, durée, `aborted` |
| `GET/POST/DELETE /__admin/faults` | Cible `path` (suffixe `*` = préfixe), `method`, `query` ; réponse `status` (+ `body`, `headers`, `delayMs`) ou `drop: true` ; `skip`, `times` (0 = toujours) |

Exemple : `POST /__admin/faults {"path":"/products","query":{"page":"37"},"status":401,"times":1}`.

## Identifiants et données de test (à créer par les plans qui en ont besoin)

| Élément | Valeur |
|---|---|
| Utilisateurs | `demo`/`demo`, `ada`/`lovelace` |
| Clé d'API | `test-api-key` (header `X-Api-Key` ou query `api_key`) |
| Clients OAuth | `test-client`/`test-secret` (confidentiel), `public-client` (PKCE obligatoire) |
| Catalogue | `PRODUCT_COUNT` produits (1 234 par défaut, ≤ 2 millions), `id, sku, name, category, price, stock, createdAt` dérivés de l'id ; 8 catégories |

## Routes à ajouter par plan

| Plan | Routes |
|---|---|
| 13 | Echo enrichi (JSON, urlencoded, multipart résumé taille + SHA-256, binaire), `/get`, `/post`…, `/headers`, `/redirect/:n`, `/redirect-to`, `/drip`, `POST /soap/raw` |
| 14 | `POST /auth/login` (jeton + cookie `session`), `GET /auth/me`, `GET /products?page=&size=` protégé |
| 16 | `/basic-auth/:u/:p`, `/bearer`, `/api-key`, `/digest-auth/:u/:p` |
| 17 | `/gzip`, `/deflate`, `/brotli`, `/html`, `/xml`, `/image/png`, `/pdf` |
| 19 | `/cookies`, `/cookies/set`, `/cookies/delete` |
| 20 | `POST/GET /graphql` |
| 22 | `GET /openapi.json` |
| 26, 27 | CRUD `/products/:id` (422 si invalide), réponses pour `pm-compat` |
| 28 | `/oauth/authorize`, `/oauth/token`, `/oauth/userinfo`, `POST /auth/refresh`, vérifs OAuth 1.0a, SigV4, Hawk, JWT, EdgeGrid |
| 29 | `/mtls`, certificats expiré et autosigné, proxy `CONNECT` authentifié |
| 31–33 | Pagination (5 formes), `/categories`, `/jobs` (202 + polling), 429 + `Retry-After` |
| 42 | `/ws/*` ; lot P4 : broker STOMP |
| 43 | `/sse`, `/sse/post`, `/sse/typed`, `/sse/llm` |
| 44 | Socket.IO v2, v3, v4 |
| 45 | Subscriptions, upload, APQ, batching, `@defer`, relay |
| 46 | SOAP 1.1/1.2 + WSDL, Faults, WS-Security, MTOM |
| 47, 48 | gRPC + reflection ; broker MQTT (aedes) |
| 49 | HTTP/2 TLS + ALPN (existe : `HTTPS_PORT`) ; HTTP/3 : conteneur local |
| 50, 51 | LLM factice OpenAI/Anthropic ; serveur MCP factice |
| 53, 54 | `/v2/…` qui s'écarte de la spec, spec modifiable |
| 61, 62 | Pages HTML qui appellent l'API ; `GET /load/ok` |

Hors backend : NTLM/Kerberos (conteneur IIS ou Samba), banc de débit du moteur de charge (cible native).

## Règles
- Écoute `127.0.0.1` seulement, aucun appel sortant. Déterministe (graine). Paquet npm seulement si un protocole l'exige.
- Toute entrée invalide → 400 explicite. Limites : body ≤ 50 Mo, `bytes` ≤ 100 Mo, journal ≤ 10 000.

## Critères d'acceptation
- [x] `npm start` démarre le serveur ; `GET /` liste les routes ; le README est à jour.
- [x] La fixture `uf-testkit` lance et arrête une instance par test Rust, sur un port libre.
- [x] Chaque route a au moins un test `node:test`, lancé par `cargo xtask check`.
- [x] Toute entrée invalide donne un 400 explicite, jamais un 500 ; limites de taille appliquées (body ≤ 50 Mo, `bytes` ≤ 100 Mo, journal ≤ 10 000 entrées).
