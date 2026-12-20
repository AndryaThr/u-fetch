# 56 : Planificateur et recettes CI

> Remplace les Monitors de Postman : exécutions planifiées en local, et recettes prêtes à l'emploi pour la CI.

**Phase :** P4 · **Dépend de :** [29](29-runner.md), [33](33-cli-profils.md)

## Périmètre
- **`ufetch schedule`** : planifier une collection, un dossier ou une automatisation (syntaxe cron ou intervalle), avec environnement et profil.
  - Exécution par le planificateur de l'OS (Planificateur de tâches Windows, timer systemd utilisateur ou cron sous Linux) : aucun démon permanent.
  - Liste, désactivation, suppression des planifications ; historique des exécutions et rapports.
  - Exemple : export nocturne du catalogue (plan 32).
- **Recettes CI** documentées et testées : GitHub Actions, GitLab CI, Azure Pipelines (image Docker du CLI, rapports JUnit, cache).

## Critères d'acceptation
- [ ] Une planification créée par `ufetch schedule` s'exécute sous Windows et sous Linux et produit son rapport.
- [ ] Chaque recette CI tourne dans un dépôt d'exemple.
