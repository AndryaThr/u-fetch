# 30 : Collection Runner et rapports

> Exécuter une collection ou un dossier comme le runner de Postman et Newman : itérations, fichiers de données, délais, `setNextRequest`, rapports CLI, JSON, JUnit et HTML.

**Phase :** P2 · **Dépend de :** [26](26-scripts-pm.md), [27](27-tests-assertions.md)

## Périmètre
- Sélection et **ordre** des requêtes ; **itérations** ; **délai** entre requêtes ; **fichiers de données** CSV/JSON (portée « données ») ; persistance ou non des variables ; arrêt au premier échec ; `pm.execution.setNextRequest` / `skipRequest`.
- UI : écran de lancement, progression en direct, résultats par requête et par itération, filtre sur les échecs, relance des échecs.
- **Reporters** : cli, json, **JUnit**, HTML autonome. Chaque exécution est enregistrée dans l'historique.
- Moteur `uf-runner` au-dessus du pipeline d'envoi : connexions et sessions TLS réutilisées.
- Exécution par `ufetch run` (plan 34), y compris d'une **collection Postman directement**, sans conversion.

## Compatibilité
Test comparatif **Newman vs `ufetch run`** (`cargo xtask e2e`, Newman installé par npm) sur le corpus : mêmes requêtes émises (capturées par le backend de test) et mêmes résultats d'assertions.

## Critères d'acceptation
- [ ] 1 000 requêtes avec tests contre le backend local en < 3 s (banc).
- [ ] Résultats identiques à Newman sur tout le corpus.
- [ ] Le rapport JUnit est lu correctement par GitHub Actions et GitLab CI.
