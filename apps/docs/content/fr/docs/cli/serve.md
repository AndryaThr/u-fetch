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

## Relais d’équipe

Seul, un navigateur ne joint que les API qui l’autorisent (CORS). Quand chacun ne peut pas lancer un agent, un serveur peut transmettre les requêtes de toute l’équipe :

```bash
ufetch serve --relay --port 7717 --allowed-hosts "api.example.com,*.interne.example.com" --tokens equipe.txt
```

`equipe.txt` contient un membre par ligne, un nom puis un jeton d’au moins 20 caractères :

```text
# openssl rand -hex 24
ada 3f9c1d0b7a5e4c2f8d6b1a0e9c7f5d3b
```

Chaque membre ouvre une fois `https://relais.example.com/#relay=<son jeton>` ; le navigateur le retient.

- Le relais ne fait que transmettre des requêtes HTTP, y compris git en HTTPS. Il ne lance aucune commande, ne lit aucun fichier et ne détient aucun secret de l’équipe. WebSocket, gRPC et MQTT n’y passent pas.
- Il ne joint que les hôtes de `--allowed-hosts`, redirections comprises. Un hôte sans port autorise 80 et 443.
- Il écrit une ligne par requête : la date, le membre, la méthode, l’adresse sans ses paramètres et le résultat.
- Il parle en HTTP simple. Placez un proxy HTTPS devant lui : sans HTTPS, les navigateurs refusent la version web, et les jetons ne doivent pas circuler en clair.
- Pour retirer un membre, effacez sa ligne et redémarrez le relais.

## Fichiers

Un navigateur ne dit pas où se trouve un dossier. Quand u-fetch en demande un, écrivez son chemin. Les fichiers enregistrés vont dans les téléchargements du navigateur.

## Options

<!-- options -->

Sert l’interface web sur cet ordinateur, avec tout ce que fait l’application de bureau.

**Options**

- `--port <port>` : Port de l’agent. 0 en choisit un libre. [7717]
- `--allow-origin <allow-origin>` : Autre adresse web autorisée à utiliser l’agent, comme https://fetch.example.com. Répétable.
- `--relay` : Lance plutôt un relais d’équipe : il ne fait que transmettre des requêtes HTTP, pour les membres qui ont un jeton et vers les hôtes de --allowed-hosts.
- `--host <host>` : Adresse où le relais écoute. [0.0.0.0]
- `--allowed-hosts <allowed-hosts>` : Hôte que le relais peut joindre : api.example.com, *.example.com ou hôte:port. Répétable, ou séparés par des virgules.
- `--tokens <tokens>` : Fichier des membres de l’équipe, un par ligne : un nom, un espace, un jeton d’au moins 20 caractères.

<!-- /options -->
