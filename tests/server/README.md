# Backend de test d'u-fetch

Serveur HTTP **local** (`127.0.0.1` uniquement) qui sert de cible aux tests d'intégration, E2E, de compatibilité et de performance ([plan 04](../../docs/plans/04-backend-de-test.md)). Node ≥ 22 suffit pour le HTTP ; seul le service gRPC dépend de paquets npm (`yarn install` à la racine).

```sh
cd tests/server
npm start        # u-fetch test server : http://127.0.0.1:4010
npm test         # tests node:test (aussi lancés par cargo xtask check)
```

Depuis Rust, la fixture `uf-testkit` démarre une instance sur un port libre (`PORT=0`) et l'arrête à la fin du test.

## Démonstration

`yarn demo`, depuis la racine, ouvre tous les services sur des ports fixes (4010 à 4020) et autorise les pages web de cette machine. Les collections d'[`examples/demo`](../../examples/demo) appellent chaque route : `cargo xtask demo` les ajoute à la copie portable de `dist`, et `yarn web:dev` les installe dans la version web. Une nouvelle route sans requête de démonstration fait échouer `test/demo.test.js`.

## Configuration

Au démarrage par variables d'environnement, puis à chaud par `PATCH /__admin/config` :

| Variable        | Clé            | Défaut              | Effet                                                         |
| --------------- | -------------- | ------------------- | ------------------------------------------------------------- |
| `PORT`, `HOST`  | —              | `4010`, `127.0.0.1` | Adresse d'écoute (`PORT=0` : port libre)                      |
| `TOKEN_TTL_MS`  | `tokenTtlMs`   | `3600000`           | Durée de vie des jetons                                       |
| `PRODUCT_COUNT` | `productCount` | `1234`              | Taille du catalogue (≤ 2 000 000)                             |
| `LATENCY_MS`    | `latencyMs`    | `0`                 | Latence ajoutée à chaque requête                              |
| `FAIL_RATE`     | `failRate`     | `0`                 | Probabilité d'un 503 (tirage déterministe)                    |
| `RATE_LIMIT`    | `rateLimit`    | `null`              | `{"requests":N,"windowMs":M}` → 429 + `Retry-After`           |
| `CORS`          | `cors`         | `false`             | `CORS=1` : répond aux pages web de `localhost` et `127.0.0.1` |
| `GRPC_PORT`     | —              | —                   | Ouvre le service gRPC en clair sur ce port (0 : libre)        |
| `GRPCS_PORT`    | —              | —                   | Même service en TLS                                           |
| `MQTT_PORT`     | —              | —                   | Ouvre le broker MQTT en TCP sur ce port (0 : libre)           |
| `MQTTS_PORT`    | —              | —                   | Même broker en TLS                                            |
| `MQTTWS_PORT`   | —              | —                   | Même broker sur WebSocket                                     |

Une clé inconnue ou une valeur invalide donne un 400.

## Routes

`GET /` liste toutes les routes avec leur description.

| Route                                                                  | Effet                                                                                                                                                      |
| ---------------------------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `GET /health`                                                          | `{"status":"ok"}`                                                                                                                                          |
| `GET /load/ok`                                                         | `{"ok":true}`, petite réponse fixe pour les tests de charge                                                                                                |
| `ANY /anything`, `ANY /anything/*`                                     | Echo : méthode, URL, query, headers, cookies, body (texte, ou base64 s'il est binaire)                                                                     |
| `ANY /status/:code`                                                    | Répond avec ce statut (200 à 599)                                                                                                                          |
| `ANY /delay/:ms`                                                       | Attend `ms` (≤ 60 000) puis renvoie l'echo                                                                                                                 |
| `GET /bytes/:n?seed=`                                                  | `n` octets déterministes (≤ 100 Mo)                                                                                                                        |
| `GET /json/large?items=`                                               | Tableau JSON produit en flux (≤ 10 000 000 éléments, défaut 1 000)                                                                                         |
| `GET /openapi.json`                                                    | Spécification OpenAPI 3.1 des routes publiques (serveur = origine de la requête)                                                                           |
| `GET /categories`, `GET /products?category=`                           | Les 8 catégories ; catalogue paginé (Bearer requis), entier ou d'une catégorie                                                                             |
| `GET /products/{offset,cursor,link,next}`                              | Même catalogue par décalage, curseur, header `Link` ou URL complète (Bearer requis)                                                                        |
| `POST /jobs`, `GET /jobs/:id`                                          | Tâche longue : `{"durationMs","fail"}` → 202 + `Location`, puis `pending` → `running` → `done` ou `failed`                                                 |
| `GET, POST /notes`, `GET, PUT, PATCH, DELETE /notes/:id`               | CRUD sans authentification ; `?q=`, `?tag=`, `?done=` filtrent la liste                                                                                    |
| `GET /csv`, `/yaml`, `/ndjson`, `/latin1`, `/image/svg`, `/html/table` | Un contenu fixe par format                                                                                                                                 |
| `GET /download`                                                        | CSV à enregistrer (`Content-Disposition`)                                                                                                                  |
| `GET /file/:size?length=&rate=&cut=&ranges=&name=`                     | Fichier de `size` octets (≤ 8 Go) ; sans `Content-Length` (`length=0`), à `rate` octets/s, coupé après `cut` octets, reprise par `Range` (sauf `ranges=0`) |
| `GET /endless?every=&type=`                                            | Texte sans fin, une ligne toutes les `every` ms                                                                                                            |
| `POST /upload`                                                         | Champs et fichiers reçus, avec leur taille et leur SHA-256                                                                                                 |
| `GET /etag/:tag`                                                       | 304 si `If-None-Match` vaut l'ETag                                                                                                                         |

### gRPC

`orders.v1.OrderService` (`protos/orders.proto`), avec server reflection (v1 et v1alpha en clair, v1alpha seule en TLS).

| Méthode       | Mode           | Effet                                                    |
| ------------- | -------------- | -------------------------------------------------------- |
| `GetOrder`    | unaire         | Une commande, ou une erreur avec détails `google.rpc`    |
| `WatchOrders` | flux serveur   | Plusieurs commandes                                      |
| `RecordLines` | flux client    | Total des lignes reçues                                  |
| `Chat`        | bidirectionnel | Renvoie chaque message                                   |
| `Inspect`     | unaire         | Métadonnées reçues, réponse de taille voulue et trailers |

### LLM

`POST /llm/openai/v1/chat/completions`, `/llm/anthropic/v1/messages` et `/llm/ollama/api/chat`, en flux ou non. Réponses déterministes : le dernier message est répété, un token par mot. Avec `tools`, le premier outil est appelé avec `{ "query": … }`, puis son résultat est cité. La clé `invalid` est refusée ; `?interval=` règle l'écart entre deux morceaux, en ms.

### MCP

`node tests/server/mcp/stdio.js` en stdio, `/mcp` en HTTP streamable, `/mcp/secure` avec `Authorization: Bearer test`. Outils `get_weather`, `fail`, `slow` (notifications), `env` et `spawn` (lance un processus qui dure) ; ressources `test://accueil` et `test://articles/{id}` ; prompt `saluer`. `GET /mcp/sessions` compte les sessions ouvertes.

### MQTT

Broker 3.1.1 et 5 (`aedes`), partagé par ses trois ports. Connexion anonyme, ou `mqtt` / `mqtt`. Publier sur `server/kick` fait couper la connexion de son auteur : son last will est alors publié.

### Administration

Les routes `/__admin/*` ne subissent ni pannes, ni latence, ni limite de débit, et ne sont pas journalisées.

| Route                                                               | Effet                                                                                                                                                                         |
| ------------------------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `GET`/`PATCH /__admin/config`                                       | Lire ou modifier la configuration                                                                                                                                             |
| `POST /__admin/reset`                                               | Configuration initiale, données régénérées, journal et pannes vidés                                                                                                           |
| `GET /__admin/log?path=&since=&limit=`                              | Journal : `seq`, `receivedAt` (ms, haute résolution), méthode, chemin, query, headers, body (tronqué à 64 Ko), statut, `durationMs`, `aborted`. `path` accepte un suffixe `*` |
| `DELETE /__admin/log`                                               | Vide le journal (10 000 entrées au plus)                                                                                                                                      |
| `GET`/`POST`/`DELETE /__admin/faults`, `DELETE /__admin/faults/:id` | Pannes injectées                                                                                                                                                              |

Une panne cible `path` (suffixe `*` pour un préfixe), et éventuellement `method` et `query`. Elle répond `status` (avec `body`, `headers`, `delayMs`) ou coupe la connexion (`drop: true`). `skip: N` laisse passer les N premières correspondances ; `times: N` la retire après N applications (0 = toujours).

## Limites

Body ≤ 50 Mo (sinon 413), `/bytes` ≤ 100 Mo, journal ≤ 10 000 entrées. Toute entrée invalide donne un 4xx explicite (`{"error":{"code","message"}}`), jamais un 500.

## Exemples

```sh
curl -s http://127.0.0.1:4010/anything/demo?x=1 -d 'bonjour'
curl -s -X PATCH http://127.0.0.1:4010/__admin/config -d '{"latencyMs":200}'

# Expiration de la session à la page 37 d'une pagination
curl -s -X POST http://127.0.0.1:4010/__admin/faults \
  -d '{"path":"/products","query":{"page":"37"},"status":401,"times":1}'

curl -s 'http://127.0.0.1:4010/__admin/log?path=/anything/*&limit=5'
```

## Identifiants de test

Factices et publics, utilisés par les routes ajoutées avec les plans suivants : utilisateurs `demo`/`demo` et `ada`/`lovelace`, clé d'API `test-api-key`, clients OAuth `test-client`/`test-secret` et `public-client`.
