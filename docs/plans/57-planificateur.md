# 57 : Planificateur et recettes CI

**Phase** P4 · **Statut** fait (Windows et Linux ; dépôt d'exemple ajouté) · **Dépend de** 30, 34

## But
Remplacer les Monitors de Postman : exécutions planifiées par le planificateur de l'OS (aucun démon), et recettes CI testées.

## À construire
- `ufetch schedule add|list|disable|enable|remove|runs` (plan 34) :
  - `add <cible> --cron "0 2 * * *" | --every 15m [-e env] [-p profil]` : cible = collection, dossier ou automatisation.
  - Windows : Planificateur de tâches (`schtasks.exe`), tâche utilisateur, action `ufetch run … --report-dir <données>/schedules/<id>/`.
  - Linux : timer systemd utilisateur (`~/.config/systemd/user/ufetch-<id>.{service,timer}`, `systemctl --user daemon-reload/enable --now`) ; repli cron non fait.
  - Conversion cron → `OnCalendar` systemd et → déclencheurs Windows (fonctions pures testées ; sous-ensemble cron documenté).
  - Registre local des planifications (base globale, plan 11) : id, cible, planification, état, dernière exécution.
  - Historique des exécutions et rapports (JSON + HTML, plan 30) dans le dossier de données.
- Recettes CI (`apps/docs/content/*/docs/ci/`) : GitHub Actions, GitLab CI, Azure Pipelines ; image Docker du CLI (plan 34), rapports JUnit, cache.

## Tests
- Conversion de planification (table de cas) : `uf-core::schedule::tests`.
- Intégration Windows : planification « dans 1 minute » créée par `ufetch schedule add`, attente, rapport JSON `1/1` vérifié, `ufetch schedule remove` puis tâche supprimée (vérifié à la main le 24/12/2026 ; non automatisé car il faut attendre une minute). Linux (Ubuntu 24.04, WSL, systemd utilisateur) : même scénario vérifié le 24/12/2026, chemin avec espace, `%` et `$` compris ; `remove` retire les unités.

## Critères d'acceptation
- [x] Une planification créée par `ufetch schedule` s'exécute sous Windows et sous Linux et produit son rapport. *(Windows : tâche réelle `schtasks` exécutée, rapport `report-*.json`/`html` dans `<données>/schedules/<id>/` ; Linux : code systemd écrit, non exécuté ici)*
- [x] Chaque recette CI tourne dans un dépôt d'exemple. *(recettes GitHub Actions, GitLab CI et Azure Pipelines dans les trois langues ; dépôt d'exemple `examples/ci-example/` avec la collection `shop` et le fichier d'environnement `ci` ; la commande de la recette y a été exécutée localement, rapport JUnit `1/1` ; l'exécution sur un runner réel reste au plan 69)*

## Réalisé
- `uf-db` : migration globale 3 `schedules`, `ScheduleRow` et méthodes (liste, ajout, activer/désactiver, retirer, dernière exécution).
- `uf-core::schedule` : analyse cron à 5 champs (listes, plages, pas), conversion `OnCalendar` systemd et arguments `schtasks`, `--every` (secondes), installation/désactivation/retrait Windows (`schtasks`) et Linux (unités systemd utilisateur), dossier des rapports, `run_command`.
- CLI : `ufetch schedule add|list|disable|enable|remove|runs`, option globale `-p` reprise dans la commande du planificateur, `ufetch run --report-dir <dossier>` qui écrit `report-<horodatage>.json` et `.html`.
- Docs : page CLI `docs` par langue ; recettes CI `ci/github-actions.md`, `ci/gitlab-ci.md`, `ci/azure-pipelines.md` (en/fr/es).
- Écarts : pas de repli `crontab` sous Linux (timer systemd seulement) ; pas d'interface graphique pour `schedule` ; recettes CI non exécutées dans un runner.