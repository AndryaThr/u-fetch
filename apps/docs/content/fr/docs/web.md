# Version web

L’[application web](https://u-fetch.herilanto.com/app/) fonctionne entièrement dans votre navigateur : sans compte, et sans serveur qui voie vos données. Une fois ouverte, elle marche hors ligne et s’installe comme une application.

## Où vivent les collections

- **Dans le navigateur** : un stockage privé de ce navigateur. Effacer les données du site le supprime, et la navigation privée ne garde rien : exportez régulièrement vos collections.
- **Dossier de cet ordinateur** (Chrome, Edge) : un vrai dossier, que l’application de bureau peut ouvrir aussi. Le navigateur redemande votre accord à chaque visite, sauf si vous l’accordez pour de bon.

Un seul onglet à la fois peut ouvrir u-fetch.

## Ce qui manque

Ces fonctions sont affichées, mais demandent l’[application de bureau](../downloads.md), gratuite. Le bouton **(i)**, en bas à gauche, en rappelle la liste.

- **Git** : ouvrir un dépôt, valider, synchroniser.
- **Plugins**.
- **Proxy de capture**.
- **Tests de charge**.
- **gRPC** et **MCP**.

## Ce qu’un navigateur ne permet pas

Pour lever ces limites sans installer l’application de bureau, reliez la page à l’agent `ufetch serve`, qui tourne sur votre ordinateur, ou à un relais d’équipe.

| Fonction                                                  | Navigateur seul            | Avec un relais             | Avec l’agent |
| --------------------------------------------------------- | -------------------------- | -------------------------- | ------------ |
| API qui n’autorise pas les navigateurs (CORS)             | non                        | oui                        | oui          |
| `Cookie`, `Host`, `Origin` et autres en-têtes réservés    | non                        | oui                        | oui          |
| Certificats clients, proxys, version HTTP, NTLM, Kerberos | non                        | non                        | oui          |
| Temps détaillés                                           | si le serveur l’autorise   | partiels                   | oui          |
| WebSocket, flux d’événements                              | sans en-têtes de connexion | sans en-têtes de connexion | oui          |
| gRPC, MQTT par TCP, git par SSH                           | non                        | non                        | oui          |

Avec l’agent, toutes les fonctions de la liste précédente reviennent ; avec un relais, git en HTTPS seulement. L’agent et le relais sont décrits dans [`ufetch serve`](cli/serve.md).

## Secrets

Un navigateur n’a pas de trousseau système : les secrets et les jetons vont dans un coffre chiffré. Vous choisissez sa phrase de passe la première fois, et la retapez à chaque visite. Une phrase de passe perdue ne se retrouve pas.

## Connexion OAuth 2

Le fournisseur renvoie vers `callback.html`, dans le dossier de l’application (`https://u-fetch.herilanto.com/app/callback.html`) : ajoutez cette adresse aux adresses de retour de votre client OAuth.
