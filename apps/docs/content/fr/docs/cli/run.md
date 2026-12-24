# `ufetch run`

Les scripts d’une collection ne s’exécutent que si vous les avez autorisés, dans l’application ou avec `ufetch collections trust`. Dans une tâche de CI, utilisez `--trust`.

Une collection Postman s’exécute directement, sans conversion. Après Ctrl+C, `--resume` reprend une automatisation là où elle s’est arrêtée.

```bash
ufetch run ./shop -e staging --reporters cli,junit
ufetch run ./shop/collection/users -d users.csv
ufetch run ./shop/automations/export.auto.yaml --output users.csv
ufetch run catalog.postman_collection.json -e staging.postman_environment.json
```

## Options

<!-- options -->

Exécute une collection, un dossier, une requête, une automatisation ou un fichier Postman.

**Arguments**

- `target` : Collection, dossier ou fichier : un chemin ou un nom connu. [.]

**Options**

- `-e`, `--environment <environment>` : Environnement à utiliser : un nom, un identifiant ou un fichier.
- `-g`, `--globals <globals>` : Fichier de variables globales.
- `--env-var <env-var>` : Donne une variable d’environnement de la requête : nom=valeur. Répétable.
- `--env-var-from-env <env-var-from-env>` : Donne une variable secrète depuis une variable du système : nom=VARIABLE. Répétable.
- `--global-var <global-var>` : Donne une variable globale : nom=valeur. Répétable.
- `--timeout-request <timeout-request>` : Durée maximale d’une requête, en millisecondes.
- `-k`, `--insecure` : Ne vérifie pas les certificats TLS.
- `--trust` : Autorise les scripts pour cette exécution seulement.
- `--persist-variables` : Enregistre les variables modifiées par les scripts.
- `--update-snapshots` : Remplace les snapshots au lieu de les comparer.
- `-n`, `--iterations <iterations>` : Nombre d’itérations. Par défaut, une par ligne de données.
- `-d`, `--iteration-data <iteration-data>` : Fichier CSV ou JSON avec les données de chaque itération.
- `--delay-request <delay-request>` : Pause entre deux requêtes, en millisecondes. [0]
- `--bail` : S’arrête au premier échec.
- `-r`, `--reporters <cli|json|junit|html>` : Rapports à produire, séparés par des virgules. [cli]
- `--reporter-json-export <reporter-json-export>` : Fichier du rapport JSON.
- `--reporter-junit-export <reporter-junit-export>` : Fichier du rapport JUnit.
- `--reporter-html-export <reporter-html-export>` : Fichier du rapport HTML.
- `--report-dir <report-dir>` : Dossier où écrire les rapports horodatés.
- `--export-environment <export-environment>` : Écrit l’environnement après l’exécution dans un fichier Postman, sans valeur secrète.
- `--input <input>` : Entrée de l’automatisation : nom=valeur. Répétable.
- `--input-from-env <input-from-env>` : Entrée de l’automatisation lue dans une variable du système : nom=VARIABLE. Répétable.
- `--from-step <from-step>` : Commence l’automatisation à cette étape.
- `--resume` : Reprend la dernière exécution interrompue de l’automatisation.
- `-o`, `--output <output>` : Fichier écrit par l’automatisation, à la place de celui qu’elle définit.
- `--watch` : Relance la cible à chaque changement des fichiers surveillés ou à intervalle fixe.
- `--watch-path <watch-path>` : Dossier ou fichier externe à surveiller en plus de la collection. Répétable.
- `--interval <interval>` : Intervalle de relance du mode watch : 500ms, 10s, 2m…

<!-- /options -->
