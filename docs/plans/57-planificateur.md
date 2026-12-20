# 57 : Planificateur et recettes CI

**Phase** P4 · **Statut** à faire · **Dépend de** 30, 34

## But
Remplacer les Monitors de Postman : exécutions planifiées par le planificateur de l'OS (aucun démon), et recettes CI testées.

## À construire
- `ufetch schedule add|list|disable|enable|remove|runs` (plan 34) :
  - `add <cible> --cron "0 2 * * *" | --every 15m [-e env] [-p profil]` : cible = collection, dossier ou automatisation.
  - Windows : Planificateur de tâches (`schtasks.exe` ou API COM `ITaskService` via la crate `windows`), tâche utilisateur, action `ufetch run … --report-dir <données>/schedules/<id>/`.
  - Linux : timer systemd utilisateur (`~/.config/systemd/user/ufetch-<id>.{service,timer}`, `systemctl --user daemon-reload/enable --now`) ; repli cron (`crontab -l`/`crontab -`) si systemd utilisateur absent.
  - Conversion cron → `OnCalendar` systemd et → déclencheurs Windows (fonctions pures testées ; sous-ensemble cron documenté).
  - Registre local des planifications (base globale, plan 11) : id, cible, planification, état, dernière exécution.
  - Historique des exécutions et rapports (JSON + HTML, plan 30) dans le dossier de données.
- Recettes CI (`apps/docs/content/*/docs/ci/`) : GitHub Actions, GitLab CI, Azure Pipelines ; image Docker du CLI (plan 34), rapports JUnit, cache. Chaque recette testée dans un dépôt d'exemple (après le plan 69 pour GitHub ; GitLab/Azure : dépôts d'exemple manuels documentés).

## Tests
- Conversion de planification (table de cas).
- Intégration Windows et Linux : planification « dans 1 minute », attendre, vérifier le rapport ; nettoyage.

## Critères d'acceptation
- [ ] Une planification créée par `ufetch schedule` s'exécute sous Windows et sous Linux et produit son rapport.
- [ ] Chaque recette CI tourne dans un dépôt d'exemple.
