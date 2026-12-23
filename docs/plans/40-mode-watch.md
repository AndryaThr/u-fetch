# 40 : Mode watch

**Phase** P2 · **Statut** fait (Windows ; Ctrl+C du CLI testé sous Unix ; sous Windows, Ctrl+Break vérifié à la main → 130) · **Dépend de** 27, 30

## But
Rejouer une requête, un dossier ou une automatisation (tests compris) dès qu'un fichier change ou à intervalle fixe.

## À construire
- `crates/uf-core/src/watch_run.rs` : `WatchRun { target: Request | Folder | Automation, triggers: { collection: bool, paths: Vec<PathBuf>, interval: Option<Duration> }, debounce: Duration /*défaut 300 ms*/ }`.
- Réutilise le watcher du plan 12 (`notify` + debounce) pour la collection et les dossiers externes (code source de l'API) ; intervalle par minuterie.
- Une exécution à la fois : un déclenchement pendant une exécution est fusionné en une seule relance à la fin (pas de file infinie).
- Arrêt : annule l'exécution en cours (runner, plan 30) et ferme les watchers ; aucune exécution orpheline.
- Résultats : historique des exécutions du mode watch (évolution des tests), événement `regression` quand un test passe de vert à rouge.
- UI : panneau dédié (dernier résultat, tendance des tests), notification discrète (toast) sur régression.
- CLI (plan 34) : `ufetch run <cible> --watch [--watch-path ./src] [--interval 10s]` ; Ctrl+C arrête proprement (code 130).

## Tests
- 50 modifications de fichiers en rafale → une seule exécution.
- Arrêt pendant une exécution : plus aucune requête reçue par le backend après l'arrêt (journal).

## Critères d'acceptation
- [x] Une modification d'un fichier surveillé relance la cible une seule fois (debounce).
- [x] Arrêt propre du mode watch, sans exécution orpheline.

## Réalisé
- `crates/uf-core/src/watch_run.rs` : `WatchRun { target, triggers, debounce, environment }`, `check`, `run`, `history` ; événements `WatchEvent` (`runStarted`, `runFinished`, `regression`, `failed`, `stopped`) et résultats `WatchRecord` (bilan, état de chaque test, régressions, erreur).
- `watch::watch_with` : le watcher du plan 12 (`notify`) avec un debounce paramétrable, réutilisé par la surveillance de la collection (même filtre `tree::relevant`) et par les chemins externes (dossier récursif, fichier via son dossier parent). Minuteur d'intervalle à part.
- Une seule exécution à la fois : les déclenchements reçus pendant celle-ci sont drainés et deviennent une seule relance après le debounce ; les tics d'intervalle échus pendant une exécution aussi.
- Exécution : `runner::build_plan` / `runner::run` pour une requête ou un dossier (une itération, sans données), `automation::execute` pour une automatisation (un pont appelle `Control::stop` quand l'arrêt est demandé). L'arrêt attend le fil : l'envoi en vol est annulé par le `send` du `Pipeline` (`send::wait_unless`) et les watchers sont lâchés avant le retour.
- Historique : table `watch_runs` de `.ufetch/local.db` (migration 9, 50 résultats par cible, `MAX_WATCH_RUNS`), relue par `watch_run::history` et au démarrage d'une session pour détecter une régression d'une session à l'autre. Un test est identifié par `Requête › test` (ou `Étape › test`).
- IPC Tauri : `watch_start(collectionId, run, onEvent) -> watchId`, `watch_stop(watchId)` (joint le fil avant de rendre la main) et `watch_history(collectionId, target, limit)`. Types specta `WatchRun`, `WatchTarget`, `WatchTriggers`, `WatchEvent`, `WatchRecord`, `WatchTest` ; `Transport` UI et transport Tauri à jour ; bindings régénérés.
- UI : outil « Mode watch » (rail et palette) : cible (collection, dossier, requête, automatisation), déclencheurs (collection, chemins externes, intervalle, debounce), démarrage/arrêt, dernier résultat, tendance (un carré vert ou rouge par résultat, 50 derniers), toast de régression auto-effacé. Fermer le panneau arrête la surveillance.
- CLI : `ufetch run <cible> --watch [--watch-path <chemin>]… [--interval 10s]` ; `--interval` accepte `ms`, `s`, `m`, `h` (sans unité : secondes). Sortie humaine : un bilan par exécution, tests en échec, régression sur stderr ; format machine : un `WatchRecord` par exécution. Ctrl+C rend 130 après l'arrêt propre.
- Tests : `crates/uf-core/tests/watch_run.rs` (7 : 50 écritures en rafale → une exécution ; arrêt pendant un envoi `/delay/5000` → moins de 2 s et aucune requête reçue après l'arrêt ; déclenchements pendant une exécution → une relance ; régression vert → rouge et absence de faux positif quand le test était déjà rouge avant la session ; automatisation au minuteur ; chemins externes dossier et fichier ; spécifications invalides), `apps/cli/tests/run.rs::watch_reruns_on_change_and_stops` (relance sur modification, bilan, code 130 sous Unix, rien après l'arrêt), la rétention de l'historique dans `uf-db`, et `packages/ui/src/watch/watch.test.tsx` (2 tests).

## Décisions et écarts
- `Duration` en Rust, millisecondes en JSON/TS (`debounce` et `interval` sont des nombres) ; `paths` reste `Vec<PathBuf>` en Rust et `string[]` en TypeScript. Champs ajoutés au plan : `environment` (honorer `-e`) et les événements `runStarted`, `failed`, `stopped`.
- Le CLI attache toujours la surveillance de la collection ; `--watch-path` et `--interval` s'y ajoutent. Les options de runner incompatibles avec le mode watch (itérations, données d'itération, délai, `--bail`, rapports et exports, `--persist-variables`, entrées, reprise et sortie d'automatisation) sont refusées par `cli-watch-option` ; `-e`, variables, `--trust`, `--insecure`, `--timeout-request` et `--update-snapshots` sont honorés.
- Pas de données d'itération, pas de reprise (`--resume`), pas de rapports exportés pendant le watch.
- UI : panneau = outil modal du rail (comme le runner), pas un onglet permanent ; il s'arrête à la fermeture. Le toast est dans ce panneau.
- Ctrl+C du CLI : test d'intégration seulement sous Unix (comme le test existant des automatisations) ; sous Windows, un essai à la main par `GenerateConsoleCtrlEvent(CTRL_BREAK_EVENT)` (même gestionnaire `ctrlc` que Ctrl+C) rend bien 130.
- `watch_run::run` compte les tics d'intervalle échus pendant une exécution comme un seul déclenchement à la fin (intervalle = fréquence, pas de rattrapage en rafale).
