# 14 : Variables et environnements

**Phase** P1 · **Statut** à faire · **Dépend de** 03, 13 · **Suite** 15

## But
Portées de variables de Postman, templates `{{nom}}`, variables dynamiques `$random*` hors ligne, résolution visible (valeur + portée d'origine) et diagnostics de collection.

## Portées (de la plus faible à la plus forte, comme Postman)
`global` < `collection` < `environment` < `data` (itération du runner, plan 30) < `local` (scripts, plan 26).
- `global` : table `globals` de la base globale (plan 11), commune aux collections.
- `collection` : `variables` du `_folder.yaml` racine ; les `variables` des dossiers intermédiaires s'appliquent comme portée collection plus spécifique (documenter la règle choisie et la tester contre Postman).
- `environment` : `environments/*.yaml` actif.

Valeur initiale (commitée) vs valeur courante : la valeur courante vit dans `.ufetch/overrides.yaml` (jamais commité) : `{ environments: { <envId>: { <var>: valeur } }, collection: { … }, activeEnvironment: <envId> }`. Valeur secrète : plan 15.

## À construire

### Moteur (`crates/uf-vars`, portable)
- `Scope { kind: ScopeKind, name: String, vars: Vec<(String, Value)> }`, `Resolver::new(scopes)`.
- `resolve(&self, name) -> Option<Resolved { value, scope: ScopeKind, scope_name }>`.
- `render(&self, template: &str) -> Rendered { text, refs: Vec<VarRef { name, span, resolved: Option<Resolved> }> }` : remplace `{{nom}}` ; variables non définies laissées telles quelles et listées ; résolution récursive bornée (profondeur 10, erreur `vars-cycle`).
- Dynamiques `{{$guid}}`, `{{$timestamp}}`, `{{$isoTimestamp}}`, `{{$randomInt}}` et **toute la liste `$random*` de Postman** (tableau dans `crates/uf-vars/src/dynamic.rs`, une entrée par nom). Données faker embarquées (`include_str!` de listes), générateur pseudo-aléatoire injecté (graine fixe en test). Pas de crate faker qui ferait des appels réseau.
- Surcharge CI : `UFETCH_VAR_<nom>` et `--env-var nom=valeur` → portée la plus forte (branchés au plan 34 ; la fonction existe ici).

### Application à la requête (`crates/uf-core/src/request.rs`)
- Étape 4 du cycle du plan 13 : rendre URL, params, headers, body (contenu et champs), auth, réglages.
- `overrides.yaml` lu/écrit par `uf-core` (forme canonique, via `uf-store::yaml`).

### Diagnostics (`crates/uf-core/src/lint.rs`)
- Variables non définies, auth incohérentes (ex. `inherit` sans parent qui définit une auth), URL en dur alors qu'une variable a cette valeur, secrets en clair (valeur d'une variable `secret` présente dans un fichier). Résultat `Vec<Diagnostic { item_id, path, span, code, args }>` (codes traduits dans `locales/*/lint.ftl`).

### IPC et UI
- Commandes : `environments_list`, `environment_activate(id)`, `environment_save(env)`, `variable_set_current(scope, name, value)`, `resolve_preview(request_id) -> Vec<VarRef>`, `collection_lint() -> Vec<Diagnostic>`.
- Sélecteur d'environnement (couleur), environnement **protégé** (champ `protected: bool` à ajouter à `Environment` ; confirmation avant envoi selon `confirmations`).
- Éditeur tabulaire : nom, valeur initiale, valeur courante, secret, description.
- Extension CodeMirror `packages/ui/src/editor/variables.ts` : coloration `{{…}}`, soulignement des non définies, infobulle « `baseUrl` ← env *staging* ».
- Panneau Diagnostics.

## Backend de test (`tests/server/src/routes/auth.js`)
`POST /auth/login` (`demo`/`demo` → `{ token }` + cookie `session`), `GET /auth/me` (Bearer ou cookie), `GET /products?page=&size=` protégé (401 sans jeton ; catalogue `PRODUCT_COUNT`). Tests `node:test`.

## Tests
- Corpus de priorité : table de cas (`crates/uf-vars/tests/precedence.rs`) dont les résultats attendus viennent de Postman.
- Chaque `$random*` de la liste produit une valeur du bon format.
- `overrides.yaml` jamais créé hors de `.ufetch/` ; `git status` propre après modification d'une valeur courante.
- Intégration : login → variable `token` → `/products` 200.

## Critères d'acceptation
- [ ] L'ordre de priorité des portées est identique à Postman (tests sur un corpus de cas).
- [ ] Les valeurs courantes ne sont jamais écrites dans un fichier commité.
- [ ] Chaque `$random*` de Postman est supporté (liste testée).
- [ ] Le survol affiche la bonne portée d'origine ; le lint signale les variables non définies.
