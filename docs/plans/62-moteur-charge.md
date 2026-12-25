# 62 : Moteur de charge

**Phase** P5 · **Statut** fait · **Dépend de** 30, 31, 41

## But
Tests de charge natifs qui réutilisent requêtes, automatisations et tests : utilisateurs virtuels, paliers, latences HDR, comparaison d'exécutions, export k6. > 10 000 req/s, écart < 20 % avec `oha`.

## À construire
- Crate `crates/uf-load` sur libcurl multi (moteur du plan 13, plusieurs multi en parallèle, un par cœur) ; requêtes pré-résolues pour ne pas payer la résolution à chaque envoi quand rien ne change.
- Configuration (`*.load.yaml` ou options CLI) : `vus`, `stages: [{ durationSecs, target }]`, `durationSecs` ou `iterations`, `rate` (req/s cible, arrivée ouverte), scénario = requête, dossier ou automatisation.
- Mesures : `hdrhistogram` par requête et global (p50/p90/p99/max), débit, erreurs par type ; agrégation lock-free par thread puis fusion ; flux en direct vers l'UI par lots.
- Temps réel : N connexions simultanées, rythme d'envoi, latence par corrélation/ack (plan 41), messages/s, taux de déconnexion.
- Comparaison de deux exécutions ou branches (tableau d'écarts, régressions).
- Export k6 (`script.js` : `http.get/post`, `check`, `stages`).
- `ufetch load` (plan 34) ; rapports JSON et HTML (autonome).

## Backend de test
`GET /load/ok` (réponse minimale) pour les tests **fonctionnels** (paliers, rapports). Banc de débit : cible native (petit serveur Rust `hyper` dans `bench/src/bin/load_target.rs`), comparée à `oha`.

## Banc
`load/throughput` (req/s, plus grand = meilleur, voir le piège du plan 55) et `load/latency_vs_oha` (écart relatif des p50/p99).

## Critères d'acceptation
- [x] Au moins 10 000 req/s sur une connexion locale, latences à moins de 20 % de celles d'`oha`. *(Windows, 50 connexions, médiane de 5 tours : 36 900 req/s contre 36 900 à 38 200 pour `oha`, p50 et p99 à moins de 5 %. Budgets `load/throughput` et `load/latency_vs_oha`)*
- [x] Le script k6 exporté reproduit le scénario. *(`the_k6_script_sends_the_same_requests_without_the_secrets` : le script est exécuté et le backend reçoit les mêmes requêtes)*

## Réalisé
- `crates/uf-load` : rythme (`plan.rs`), threads et mesures (`campaign.rs`), un `Multi` libcurl par thread (`http.rs`), connexions temps réel (`realtime.rs`), rapport et comparaison (`report.rs`), HTML (`html.rs`), k6 (`k6.rs`). La crate ne connaît pas les collections.
- `uf-core::load` : fichiers `loads/*.load.yaml`, scénarios (requête, dossier, automatisation, WebSocket, SSE), 50 derniers rapports dans `.ufetch/loads`.
- `ufetch load` : fichier, chemin de la collection ou URL ; limites, rapports JSON et HTML, `--compare`, `--export-k6`.
- Écran `packages/ui/src/load/` : réglages, courbes en direct, comparaison, exports. Guide `apps/docs/content/*/docs/load.md`.
- `GET /load/ok` dans le backend de test.

## Décisions et écarts
- Une requête sans script, valeur générée ni signature est préparée une fois par seconde (un jeton peut expirer) ; les autres le sont à chaque envoi.
- Ses tests décident seuls si une réponse est un échec ; sans test, un statut 400 ou plus en est un. Sans `maxErrorRate`, le moindre échec fait échouer le test.
- Avec `rate`, un départ sans utilisateur virtuel libre est abandonné après 100 ms et compté, comme dans k6. La latence va de l'envoi à la fin de la réponse.
- Rien n'entre dans l'historique, les cookies ni les variables enregistrées.
- Socket.IO, gRPC, MQTT et MCP ne sont pas pris en charge : `load-protocol-unsupported`.
- Le script k6 ne reprend ni scripts, ni tests, ni valeurs générées ; digest, body binaire et noms de champ répétés avec un fichier sont refusés (`load-k6-unsupported`). Les secrets deviennent des variables `__ENV`.
- La cible native du banc est dans `measure load`, pas dans un binaire à part : générateurs et cible sont déjà des processus séparés.
- Les latences se comparent à `oha` à pleine charge. À débit imposé, `oha` compte aussi son propre retard de départ : les deux mesures ne disent pas la même chose.
