# 26 : Tests, assertions en un clic et snapshots

> Résultats de tests lisibles, assertions générées par un clic sur la réponse, et tests par snapshot.

**Phase :** P2 · **Dépend de :** [16](16-visualiseur-reponse.md), [25](25-scripts-pm.md)

## Périmètre
### Résultats de tests
- Onglet « Tests » de la réponse : chaque `pm.test` avec son état, son message d'échec et la ligne du script.
- Les résultats sont enregistrés dans l'historique et repris par le runner (plan 29).

### Assertions en un clic
- Clic droit sur une valeur de la réponse (JSON, et XML avec le plan 45) → « vérifier égal / type / existe / regex / longueur ».
- Le test `pm.expect` correspondant est **généré et ajouté** au script post-response, lisible et modifiable.

### Tests par snapshot
- « Figer comme référence » : la réponse devient un **golden** enregistré à côté de la requête (`*.snapshots/`), commité.
- Chemins ignorés (`$.timestamp`, `$..id`) et tolérances numériques.
- Les exécutions suivantes, y compris en CI (`ufetch run`), comparent la réponse au golden ; l'écart est affiché avec le diff sémantique (plan 38) ; « accepter le nouveau snapshot » en un clic, ou `--update-snapshots` dans le CLI.

### Validation rapide sans script
`expect: { status: [200, 201] }` dans une requête ou une étape d'automatisation (évalué en Rust).

## Critères d'acceptation
- [ ] Une assertion générée en un clic passe sur la réponse d'origine et échoue si la valeur change.
- [ ] Un snapshot avec chemins ignorés est stable entre deux exécutions du backend de test.
- [ ] `ufetch run` échoue (code 1) quand un snapshot diffère.
