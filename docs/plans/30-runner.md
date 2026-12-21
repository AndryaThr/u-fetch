# 30 : Collection Runner et rapports

**Phase** P2 · **Statut** partiel (cœur `uf-runner` et rapports livrés ; intégration hôte/UI/CLI, banc, Newman et JUnit CI à faire) · **Dépend de** 26, 27

## But
Exécuter une collection ou un dossier comme le runner Postman / Newman : ordre, itérations, données CSV/JSON, délais, `setNextRequest`, reporters cli/json/JUnit/HTML. Même moteur pour l'app et `ufetch run`.

## À construire

### Crate `crates/uf-runner` (créée ici ; logique portable, exécution réseau injectée)
- `RunPlan { items: Vec<ItemId> /*ordre*/, iterations, data: Option<DataSet>, delay_ms, persist_variables, bail /*arrêt au premier échec*/, environment }`.
- `DataSet` : CSV (crate `csv`) ou JSON (tableau d'objets) → portée `data` par itération (plan 14).
- `trait Executor { fn send(&self, req: EffectiveRequest) -> ExecOutcome; fn run_scripts(…) }` implémenté par `uf-core` (moteur HTTP du plan 13, pool de scripts du plan 26) : `uf-runner` ne dépend ni de curl ni de QuickJS.
- Boucle : pour chaque itération, pour chaque requête : pre-request → envoi → post-response → tests (plan 27) ; `setNextRequest(nom|id|null)` et `skipRequest` ; délai précis (horloge monotone).
- Événements en flux : `RunEvent::{Started, ItemStarted, ItemDone { result }, IterationDone, Finished { summary }}`.
- Résultats enregistrés dans l'historique (plan 18), avec un `run_id`.
- Connexions et sessions TLS réutilisées (moteur partagé).

### Reporters (`crates/uf-runner/src/report/`)
- `cli` (sortie lisible, couleurs si TTY), `json` (schéma documenté), `junit` (XML compatible GitHub Actions et GitLab : `testsuites > testsuite (par requête) > testcase (par test)`, `failure` avec message), `html` autonome (un fichier, CSS/JS en ligne, aucune ressource distante).

### Exécution d'une collection Postman sans conversion
- `ufetch run collection.postman.json` : import en mémoire via `uf-convert` (plan 22), puis même boucle.

### UI
- Écran de lancement (sélection et ordre par glisser-déposer, itérations, fichier de données, délai, persistance, arrêt au premier échec), progression en direct, résultats par requête et itération, filtre « échecs », relance des échecs.
- Commandes : `run_start(plan) -> run_id` + Channel de `RunEvent`, `run_cancel(run_id)`, `run_report(run_id, format) -> String`.

## Banc
`runner/1000_requests_with_tests` : collection de 1 000 requêtes avec un test chacune, contre le backend local ; budget 3 s.

## Compatibilité Newman
`cargo xtask e2e` (à créer si absent) : installe Newman via npm dans un dossier temporaire, exécute chaque collection de `tests/corpus/postman/` avec Newman puis avec `ufetch run`, compare les requêtes émises (`/__admin/log`, normalisées : ordre des headers, horodatages) et les résultats d'assertions.

## Tests
- `setNextRequest` (saut, fin anticipée), `skipRequest`, itérations avec données CSV et JSON.
- JUnit : validation contre le XSD JUnit courant ; affichage vérifié dans GitHub Actions et GitLab CI (une fois la CI en place, plan 69).

## Critères d'acceptation
- [ ] 1 000 requêtes avec tests contre le backend local en < 3 s (banc).
- [ ] Résultats identiques à Newman sur tout le corpus.
- [ ] Le rapport JUnit est lu correctement par GitHub Actions et GitLab CI.
