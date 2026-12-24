# `ufetch schedule`

Enregistre des exécutions auprès du planificateur du système : Planificateur de tâches sous Windows, timer systemd utilisateur sous Linux. Aucun démon propre. Les rapports vont dans `<données>/schedules/<id>/`.

```bash
ufetch schedule add ./shop --cron "0 2 * * *"
ufetch schedule add ./shop/automations/nightly.auto.yaml --every 15m -e prod
ufetch schedule list
ufetch schedule runs <id>
```

## Options

<!-- options -->

### `ufetch schedule add`

Ajoute une planification et l’enregistre auprès du système.

**Arguments**

- `target` : Collection, dossier ou fichier : un chemin ou un nom connu.

**Options**

- `--cron <cron>` : Expression cron à cinq champs : minute heure jour mois jour-semaine.
- `--every <every>` : Intervalle : 15m, 1h…
- `-e`, `--environment <environment>` : Environnement à utiliser : un nom, un identifiant ou un fichier.

### `ufetch schedule list`

Liste les planifications enregistrées.

### `ufetch schedule disable`

Désactive une planification.

**Arguments**

- `id` : Identifiant de la planification.

### `ufetch schedule enable`

Réactive une planification.

**Arguments**

- `id` : Identifiant de la planification.

### `ufetch schedule remove`

Retire une planification et sa tâche système.

**Arguments**

- `id` : Identifiant de la planification.

### `ufetch schedule runs`

Liste les rapports d’une planification.

**Arguments**

- `id` : Identifiant de la planification.

<!-- /options -->
