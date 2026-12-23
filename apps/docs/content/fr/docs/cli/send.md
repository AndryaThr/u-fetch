# `ufetch send`

Le corps va sur la sortie standard, le statut et les tests sur la sortie d’erreur. `ufetch send users/list | jq .` fonctionne donc.

Un statut 404 ou 500 reste une réponse : la commande échoue seulement si la requête ne peut pas partir, ou si un test ou un script échoue.

```bash
ufetch send users/list -c ./shop -e staging
ufetch send users/list -H "Accept: text/csv" -o users.csv
```

## Options

<!-- options -->

Envoie une requête et affiche sa réponse.

**Arguments**

- `request` : Requête à envoyer : identifiant, nom, chemin dans la collection ou fichier.

**Options**

- `-c`, `--collection <collection>` : Collection de la requête : un dossier ou un nom connu. Par défaut, celle du dossier courant.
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
- `-H`, `--header <header>` : Ajoute ou remplace un en-tête : « Nom: valeur ». Répétable.
- `-i`, `--include` : Affiche aussi les en-têtes de la réponse.
- `-o`, `--output <output>` : Écrit le corps de la réponse dans un fichier.
- `--duration <duration>` : Termine une session temps réel après cette durée (500ms, 10s, 2m).
- `--messages <messages>` : Termine une session temps réel après ce nombre de messages reçus.

<!-- /options -->
