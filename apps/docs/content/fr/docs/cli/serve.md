# `ufetch serve`

Utilise u-fetch dans votre navigateur : la commande sert l’interface web sur cet ordinateur et travaille pour elle. Les requêtes, git par SSH, gRPC, MQTT, les certificats clients, les proxys, les scripts et le trousseau du système marchent comme dans l’application de bureau.

```bash
ufetch serve
ufetch serve --port 8080
```

Ouvrez le lien affiché dans le terminal. Il contient un jeton, nouveau à chaque démarrage.

## Sécurité

- L’agent n’écoute que sur `127.0.0.1` : aucun autre ordinateur ne peut le joindre.
- Une page d’une autre adresse est refusée, même si elle connaît le jeton.
- Celui qui a le lien peut agir à votre place, avec vos fichiers et vos secrets. Ne le partagez pas.

## Version web hébergée ailleurs

Si votre équipe héberge la version web, autorisez son adresse :

```bash
ufetch serve --allow-origin https://fetch.example.com
```

## Fichiers

Un navigateur ne dit pas où se trouve un dossier. Quand u-fetch en demande un, écrivez son chemin. Les fichiers enregistrés vont dans les téléchargements du navigateur.

## Options

<!-- options -->

Sert l’interface web sur cet ordinateur, avec tout ce que fait l’application de bureau.

**Options**

- `--port <port>` : Port de l’agent. 0 en choisit un libre. [7717]
- `--allow-origin <allow-origin>` : Autre adresse web autorisée à utiliser l’agent, comme https://fetch.example.com. Répétable.

<!-- /options -->
