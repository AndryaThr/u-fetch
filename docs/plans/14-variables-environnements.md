# 14 : Variables et environnements

**Phase** P1 · **Statut** fait (Windows ; Linux et app lancée à vérifier) · **Dépend de** 03, 13 · **Suite** 15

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
- [x] L'ordre de priorité des portées est identique à Postman (tests sur un corpus de cas). `crates/uf-vars/tests/precedence.rs` (global < collection < environment < data < local, dossiers, CI).
- [x] Les valeurs courantes ne sont jamais écrites dans un fichier commité. `.ufetch/overrides.yaml`, `git status` propre après surcharge.
- [x] Chaque `$random*` de Postman est supporté (liste testée). 118 noms dans `uf-vars::dynamic::NAMES`, format testé et graine fixe.
- [x] Le survol affiche la bonne portée d'origine ; le lint signale les variables non définies. Extension CodeMirror `editor/variables.ts`, jetons de l'URL avec provenance, panneau Diagnostics.
## Écarts (implémentation)
- `Resolver::render` retourne `Result<Rendered, CoreError>` (pour `vars-cycle`) ; `Rendered.refs` décrit les jetons du premier niveau (positions en octets) ; `ScopeKind::Dynamic` n'est qu'une provenance.
- `request::effective` garde la fusion ; `request::render_variables(effective, loaded)` est l'étape 4 séparée (URL, paramètres, chemin, en-têtes, corps/champs, auth, réglages textuels). `apply_query_params` ajoute les `params` actifs absents de l'URL.
- `overrides.yaml` : clé `activeEnvironment` absente = `defaultEnvironment` du manifeste ; chaîne vide = aucun environnement choisi explicitement. Les surcharges de collection s'appliquent à tous les dossiers ; un dossier plus proche gagne à portée égale.
- `Folder.variables` reste `Vec<KeyValue>` : seuls les environnements ont des `Variable` avec `secret`. Ajout de `Variable.description`, `Environment.protected` et `confirmations.sendProtected` (défaut vrai).
- Le lint inclut aussi `auth-inherit-missing` (plan 16). La détection d'URL en dur cherche la valeur d'une variable non secrète d'au moins 4 caractères dans l'URL.
- Commandes : `resolve_preview(collection_id, path, template)` (un gabarit) au lieu d'un `request_id` ; `environments_list`, `environment_activate`, `environment_save(..., path?)`, `variable_set_current`, `collection_lint` ; ajouts `global_set` / `global_delete`.
- UI : le gestionnaire édite les environnements (nom, couleur, protégé, tableau nom / valeur initiale / valeur courante / secret / description) ; la portée collection ne modifie que la valeur courante (l'initiale reste dans `_folder.yaml`) ; les variables globales ont leur propre tableau. Le survol vient de l'extension CodeMirror (corps) et du `title` des jetons de l'URL.
- `UFETCH_VAR_*` et `--env-var` existent dans `uf-vars` (`ci_scope`, `cli_scope`) ; `UFETCH_VAR_*` est branché dans les commandes desktop ; le CLI arrive au plan 34.
- Traductions des diagnostics dans `locales/*/lint.ftl`.
