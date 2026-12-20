# 62 : Moteur de charge

> Tests de charge natifs en Rust qui réutilisent les requêtes, les automatisations et les tests de la collection : utilisateurs virtuels, paliers, latences HDR, comparaison entre exécutions, export k6.

**Phase :** P5 · **Dépend de :** [30](30-runner.md), [31](31-automatisations-etapes.md), [41](41-moteur-temps-reel.md)

## Périmètre
- Crate `uf-load` sur libcurl multi ; **utilisateurs virtuels**, **paliers** de montée, durée ou nombre d'itérations, rythme cible (req/s).
- Scénarios : une requête, un dossier ou une **automatisation**.
- Mesures : latences p50/p90/p99 (**histogrammes HDR**, `hdrhistogram`), débit, erreurs, en direct.
- Temps réel : N connexions simultanées, rythme d'envoi, latence par corrélation ou par ack, messages reçus par seconde, taux de déconnexion.
- **Comparaison** entre deux exécutions ou deux branches.
- **Export en script k6**.
- `ufetch load` ; rapports JSON et HTML.

## Backend de test
`GET /load/ok` pour les tests **fonctionnels** (paliers, rapports). Le banc de débit vise une cible native (nginx ou petit serveur Rust), comparée à `oha` ([04](04-backend-de-test.md)).

## Critères d'acceptation
- [ ] Au moins 20 000 req/s sur une connexion locale, latences à moins de 10 % de celles d'`oha`.
- [ ] Le script k6 exporté reproduit le scénario.
