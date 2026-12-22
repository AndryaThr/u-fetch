# 55 : Serveur de mock

**Phase** P4 · **Statut** à faire · **Dépend de** 17 (exemples), 41, 53

## But
Mock local servi depuis les exemples ou la spec : HTTP, GraphQL, SOAP, temps réel. Corps dynamiques, chaos, enregistrer puis rejouer. > 10 000 req/s.

## À construire

### Crate `crates/uf-mock`
- `hyper` + `axum` ; écoute `127.0.0.1` par défaut (`--host` explicite pour une autre interface).
- Sources : exemples `*.examples/` (statut, headers, body) et spec OpenAPI (réponses générées depuis les schémas : valeurs par type et format, `example`/`examples` prioritaires).
- Correspondance : méthode, chemin (paramètres `:id` et `{id}`), params, headers, body (JSONPath) ; choix de l'exemple par header `X-Mock-Example: <nom>` ou par règle. Table de routage précompilée au démarrage (pas d'évaluation coûteuse par requête).
- Fichier de règles facultatif `mocks/*.mock.yaml` : `{ match: { method, path, query, headers, body }, respond: { example | status, headers, body (gabarit) }, delayMs, chaos }`. Ajouter `Kind::Mock` (corpus, schéma).
- Corps dynamiques : gabarits avec faker (plan 14) et données de la requête (`{{request.body.$.name}}`, `{{request.path.id}}`).
- Chaos : latence fixe/aléatoire, taux d'erreurs, coupures (connexion fermée).
- Enregistrer puis rejouer : mode proxy devant une API réelle (moteur HTTP du plan 13), chaque réponse enregistrée comme exemple de la requête correspondante (ou nouvelle requête).
- GraphQL : réponses générées depuis le schéma (valeurs par type), surchargées par les exemples. SOAP : réponses depuis WSDL et exemples, Faults simulés.
- Temps réel (WS, SSE, Socket.IO) : règles « message qui correspond (JSONPath, regex) → réponse (gabarit) après délai » ; émissions périodiques (ticker, faker) ; rejeu d'une session enregistrée (plan 41) au rythme d'origine ou accéléré ; pannes (déconnexion après N messages, code de fermeture, latence).
- `ufetch mock [--collection] [--port] [--record <url>]` (plan 34) ; dans l'app : démarrer/arrêter, journal des requêtes reçues.

## Banc
`mock/throughput` : `oha` (installé séparément, test ignoré s'il est absent) contre `ufetch mock`, exemple statique ; budget > 10 000 req/s (mesure en req/s ; adapter la comparaison du banc : « plus grand est meilleur »).

## Tests
- Enregistrer contre le backend de test → rejouer par le mock → mêmes résultats de tests.
- Session WebSocket enregistrée rejouée avec son rythme (écarts entre messages ± 20 ms).

## Critères d'acceptation
- [ ] Plus de 10 000 req/s en local sur la machine de référence (`oha`).
- [ ] Une session enregistrée contre le backend, rejouée par le mock, donne les mêmes résultats de tests.
- [ ] Une session WebSocket enregistrée est rejouée par le mock avec son rythme.

## Piège
`xtask/src/bench.rs` ne sait comparer que « plus petit est meilleur » : ajouter un sens par mesure (champ `better: "higher"` dans `budgets.json`) avant d'y mettre des débits.
