# 40 : Mode watch

**Phase** P2 · **Statut** à faire · **Dépend de** 27, 30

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
- [ ] Une modification d'un fichier surveillé relance la cible une seule fois (debounce).
- [ ] Arrêt propre du mode watch, sans exécution orpheline.
