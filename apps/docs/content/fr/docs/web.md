# Version web

u-fetch fonctionne aussi entièrement dans un navigateur : mêmes écrans, mêmes fichiers, sans compte et sans serveur qui voie vos données. Une fois ouvert, il marche hors ligne et s’installe comme une application.

## Où vivent les collections

- **Dans le navigateur** : un stockage privé de ce navigateur. La barre du bas montre la place prise. Effacer les données du site le supprime : poussez vos collections vers un dépôt git.
- **Dossier de cet ordinateur** (Chrome, Edge) : un vrai dossier, que l’application de bureau peut ouvrir aussi. Le navigateur redemande votre accord à chaque visite, sauf si vous l’accordez pour de bon.

Un seul onglet à la fois peut ouvrir u-fetch.

## Secrets

Un navigateur n’a pas de trousseau système : les secrets, les jetons OAuth et les comptes git vont dans un coffre chiffré. Vous choisissez sa phrase de passe la première fois, et la retapez à chaque visite. Une phrase de passe perdue ne se retrouve pas.

## Git

Clonez et poussez en HTTPS avec un jeton d’accès. SSH demande l’agent : vos clés privées n’entrent jamais dans le navigateur. La plupart des forges n’autorisent pas un navigateur à joindre directement leurs dépôts : passez par l’agent ou un relais d’équipe.

Les paramètres « Fetch automatique » et « Synchroniser après chaque commit », désactivés par défaut, évitent d’oublier une copie dans le dépôt distant.

## Connexion OAuth 2

Le fournisseur renvoie vers `callback.html`, à l’adresse du site (`https://<site>/callback.html`) : ajoutez cette adresse aux adresses de retour de votre client OAuth.

## Ce qu’un navigateur ne permet pas

| Fonction                                                                  | Navigateur seul            | Avec un relais             | Avec l’agent |
| ------------------------------------------------------------------------- | -------------------------- | -------------------------- | ------------ |
| API qui n’autorise pas les navigateurs (CORS)                             | non                        | oui                        | oui          |
| `Cookie`, `Host`, `Origin` et autres en-têtes réservés                    | non                        | oui                        | oui          |
| Certificats clients, proxys, version HTTP, NTLM, Kerberos                 | non                        | non                        | oui          |
| Temps détaillés                                                           | si le serveur l’autorise   | partiels                   | oui          |
| WebSocket, flux d’événements                                              | sans en-têtes de connexion | sans en-têtes de connexion | oui          |
| gRPC, MQTT par TCP, git par SSH                                           | non                        | non                        | oui          |
| Serveurs MCP, serveur mock, proxy de capture, tests de charge, extensions | non                        | non                        | oui          |

L’agent et le relais sont décrits dans [`ufetch serve`](cli/serve.md).
