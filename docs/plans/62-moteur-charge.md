# 62 : Moteur de charge

**Phase** P5 · **Statut** à faire · **Dépend de** 30, 31, 41

## But
Tests de charge natifs qui réutilisent requêtes, automatisations et tests : utilisateurs virtuels, paliers, latences HDR, comparaison d'exécutions, export k6. > 20 000 req/s, écart < 10 % avec `oha`.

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
- [ ] Au moins 20 000 req/s sur une connexion locale, latences à moins de 10 % de celles d'`oha`.
- [ ] Le script k6 exporté reproduit le scénario.
