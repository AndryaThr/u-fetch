# Écarts connus de `pm-compat` (plan 26)

Le corpus courant contient 143 cas, tous verts (100 %) au 21 décembre 2026.
Le seuil P2 est de 95 % ; l'objectif P6 est de 99 %.

Aucun écart n'est connu sur ces cas. Les éléments volontairement hors du lot
26 restent documentés ici pour ne pas les confondre avec des régressions :

- `pm.visualizer` : plan 59 (non implémenté).
- API `uf.steps`, `uf.graphql`, `uf.xml`, `uf.soap`, `uf.ws` : plans suivants.
- Requêtes `pm.sendRequest` avec certificats/proxy avancés ou auth OAuth : ils
  passent par le moteur HTTP et bénéficient des plans 28 et 29 lorsqu'ils sont
  configurés sur la requête principale.
- Les scripts de requêtes SOAP ne sont pas repris par le modèle (le JSON
  original reste dans `ext` pour l'export).
- Le chargeur de bibliothèques distantes et les API de compte Postman (cloud,
  moniteurs, éléments privés) ne font pas partie du produit hors ligne.

Pour ajouter un cas : déposer une entrée dans `cases/*.yaml` puis lancer
`cargo test -p uf-script --test pm_compat -- --nocapture`. Un cas qui échoue
volontairement doit être justifié ici et le taux global rester ≥ 95 %.
