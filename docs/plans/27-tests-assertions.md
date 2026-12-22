# 27 : Tests, assertions en un clic et snapshots

**Phase** P2 · **Statut** fait (Windows ; Linux et app lancée à vérifier) · **Dépend de** 17, 26

## But
Résultats des `pm.test` lisibles ; assertions `pm.expect` générées par un clic sur la réponse ; tests par snapshot (golden commité) ; validation rapide `expect:` sans script.

## À construire

### Résultats
- `ScriptResult.tests` (plan 26) affichés dans l'onglet « Tests » de la réponse (état, message d'échec, ligne). Enregistrés dans l'historique (colonne `tests` du plan 18) et repris par le runner (plan 30).

### Assertions en un clic
- UI : clic droit sur une valeur du visualiseur JSON (XML au plan 46) → « égal / type / existe / regex / longueur ».
- Cœur : `assertion::generate(path: JsonPath, kind, value) -> String` (code `pm.test("…", () => pm.expect(pm.response.json().a.b).to.eql(42))`), ajouté à la fin de `scripts.postResponse` (fichier réécrit en forme canonique).

### Snapshots
- Fichier `<requête>.snapshots/<nom>.yaml` (nouveau `Kind::Snapshot`, `record!` `Snapshot { format, id, name, response: { status, headers, body }, ignore: Vec<String /*JSONPath*/>, tolerance: Vec<{ path, abs?, rel? }> }`), commité. Corpus canonique + schéma.
- `snapshot::compare(golden, response) -> Vec<Difference>` : ignore les chemins listés (`$.timestamp`, `$..id`), tolérances numériques ; affichage via le diff sémantique du plan 39 (en attendant : diff JSON simple).
- « Figer comme référence », « accepter le nouveau snapshot » (UI) ; `ufetch run --update-snapshots` (plan 34). Une différence = test échoué.

### Validation sans script
- Champ `expect: { status: [200, 201], headers?: {…}, maxTimeMs? }` sur la requête (et les étapes d'automatisation, plan 31), évalué en Rust après la réponse ; résultats ajoutés aux tests.

## Tests
- Assertion générée : passe sur la réponse d'origine, échoue si la valeur change.
- Snapshot avec chemins ignorés stable sur deux exécutions du backend de test (ids/horodatages qui changent).
- `ufetch run` : code 1 si un snapshot diffère (à vérifier au plan 34).

## Critères d'acceptation
- [x] Une assertion générée en un clic passe sur la réponse d'origine et échoue si la valeur change. Menu contextuel de l'arbre JSON + test de bout en bout.
- [x] Un snapshot avec chemins ignorés est stable entre deux exécutions du backend de test. Route `/volatile`, comparaison `snapshot::compare`, tolérances et `evaluate` en tests.
- [x] `ufetch run` échoue (code 1) quand un snapshot diffère. Testé dans `apps/cli/tests/run.rs`, avec `--update-snapshots`.
