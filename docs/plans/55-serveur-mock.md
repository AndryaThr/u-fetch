# 55 : Serveur de mock

**Phase** P4 · **Statut** fait (Windows et Linux ; débit : 28 000 req/s ou plus) · **Dépend de** 17 (exemples), 41, 53

## But
Mock local servi depuis les exemples ou la spec : HTTP, GraphQL, SOAP, temps réel. Corps dynamiques, chaos, enregistrer puis rejouer. > 10 000 req/s.

## À construire

### Crate `crates/uf-mock`
- `hyper` + `axum` ; écoute `127.0.0.1` par défaut (`--host` explicite pour une autre interface).
- Sources : exemples `*.examples/` (statut, headers, body) et spec OpenAPI (réponses générées depuis les schémas : valeurs par type et format, `example`/`examples` prioritaires).
- Correspondance : méthode, chemin (paramètres `:id` et `{id}`), params, headers, body (JSONPath) ; choix de l'exemple par header `X-Mock-Example: <nom>` ou par règle. Table de routage précompilée au démarrage.
- Fichier de règles facultatif `mocks/*.mock.yaml` : `{ match: { method, path, query, headers, body }, respond: { example | status, headers, body (gabarit) }, delayMs, chaos }`. `Kind::Mock` (corpus, schéma).
- Corps dynamiques : gabarits avec faker (plan 14) et données de la requête (`{{request.body.$.name}}`, `{{request.path.id}}`).
- Chaos : latence fixe/aléatoire, taux d'erreurs, coupures (connexion fermée).
- Enregistrer puis rejouer : mode proxy devant une API réelle (moteur HTTP du plan 13), chaque réponse enregistrée comme exemple de la requête correspondante (ou nouvelle requête).
- GraphQL : réponses générées depuis le schéma (valeurs par type), surchargées par les exemples. SOAP : réponses depuis WSDL et exemples, Faults simulés.
- Temps réel (WS, SSE, Socket.IO) : règles « message qui correspond (JSONPath, regex) → réponse (gabarit) après délai » ; émissions périodiques (ticker, faker) ; rejeu d'une session enregistrée (plan 41) au rythme d'origine ou accéléré ; pannes (déconnexion après N messages, code de fermeture, latence).
- `ufetch mock [--collection] [--port] [--host] [--record <url>]` (plan 34).

## Banc
`mock/throughput` : `oha` (installé séparément, test ignoré s'il est absent) contre `ufetch mock`, exemple statique ; budget > 10 000 req/s. Sens `better: "higher"` ajouté dans `budgets.json` et `xtask/src/bench.rs` ; mesurée le 24/12/2026 (`oha` 1.17 : `--output-format json`).

## Tests
- Enregistrer contre le backend de test → rejouer par le mock → mêmes résultats de tests (`crates/uf-mock/tests/record.rs`).
- Session WebSocket enregistrée rejouée avec son rythme (écarts entre messages ± 20 ms) (`crates/uf-mock/tests/realtime.rs`).

## Critères d'acceptation
- [x] Plus de 10 000 req/s en local sur la machine de référence (`oha`). *(28 000 à 35 000 req/s sur trois mesures `mock/throughput` le 24/12/2026, CLI `release-cli`, `oha` 1.17, Windows)*
- [x] Une session enregistrée contre le backend, rejouée par le mock, donne les mêmes résultats de tests. *(`recorded_session_replays_the_same_results`, Windows et Linux)*
- [x] Une session WebSocket enregistrée est rejouée par le mock avec son rythme. *(`archived_session_is_replayed_with_its_rhythm`, écarts ± 20 ms ; Windows et Linux)*

## Réalisé
- `crates/uf-mock` : `source` (exemples + OpenAPI + GraphQL SDL + WSDL), `route` (routage précompilé, JSONPath, `X-Mock-Example`), `template` (faker + données requête), `chaos`, `record`, `realtime` (WS/SSE/Socket.IO, tickers, rejeu d'archive, pannes), `graphql`, `server` (axum, journal).
- `uf-model::mock` + `Kind::Mock` / `Item::Mock` + corpus `mocks/*.mock.yaml` et schéma `mock.schema.json`.
- CLI `ufetch mock` (+ aide fr/en/es, page de doc).
- Tauri : commandes `mock_start/stop/info/requests` dans `apps/desktop/src-tauri/src/mock.rs`, bindings régénérés. Écran « Serveur de mock » (`packages/ui/src/mock/MockDialog.tsx`) : port, interface (avertissement hors boucle locale), API à enregistrer, journal des requêtes. Un seul serveur à la fois ; il survit à la fermeture du dialogue.
- Arrêt borné (500 ms) : un flux SSE ouvert ne le bloque plus.
- Banc : `better: "higher"`, mesure `mock/throughput` avec `oha` (ignorée si absent).
- Écarts : pas de routes Node ajoutées (le mock est Rust).
