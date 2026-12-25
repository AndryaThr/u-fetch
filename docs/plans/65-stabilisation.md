# 65 : Stabilisation 1.0

**Phase** P6 · **Statut** à faire · **Dépend de** tous les plans P1 à P5

## But
Audits, documentation complète, gel du format v1, budgets revérifiés avant la 1.0.

## À faire
- **Accessibilité** : audit manuel (clavier seul, NVDA sous Windows, Orca sous Linux, contrastes) en plus d'`axe-core` ; corriger, puis ajouter un test de non-régression par problème trouvé.
- **Sécurité** : revue de la sandbox des scripts (plan 26), Preview HTML (17), Visualizer (59), proxy (61), plugins (64), protocole `uf://` (13), serveur MCP (52), agent (67) ; campagne de fuzzing prolongée de tous les parsers (`cargo xtask fuzz` sur chaque cible, plusieurs heures) ; `cargo deny`, `cargo audit`, `yarn npm audit` propres.
- **Compatibilité** : `pm-compat` ≥ 99 % (plan 26) ; corpus d'import complété (plans 22, 35).
- **Mémoire** : atteindre le budget RAM au repos < 120 Mo (point ouvert du plan 05 : mesurer la mémoire privée de l'arbre WebView2, réduire).
- **E2E** : `cargo xtask e2e` (WebdriverIO + `tauri-driver`, Windows et Linux) couvre lancement, envoi, git, import, et le parcours hors ligne (namespace réseau Linux ou proxy qui journalise : zéro connexion hors du backend de test).
- **Documentation** complète en/fr/es ; guides de migration depuis Postman, Insomnia, Bruno, SoapUI.
- **Gel du format v1** : spécification publiée sur le site (générée depuis les JSON Schemas + règles du plan 03), engagement de compatibilité ascendante.
- **Performance** (reportée ici depuis tous les plans) : écrire les mesures des sections « Banc » des plans et leurs entrées dans `bench/budgets.json`, puis `cargo xtask bench` sur Windows et Linux, toutes mesures dans les budgets ; corriger ce qui dépasse.
- Tri des bugs ouverts.

## Critères d'acceptation
- [ ] Aucun problème bloquant ouvert à l'issue des audits.
- [ ] Tous les budgets de performance respectés sur Windows et Linux.
- [x] Spécification du format v1 ajoutée au site de documentation. `/docs/format/` (règles, engagement de compatibilité) et `/docs/format-reference/` (générée depuis `schemas/`), en trois langues.
