---
summary: L’essentiel de u-fetch dans un navigateur, sans compte. Un navigateur limite les API qu’il peut appeler ; l’application de bureau n’a pas cette limite.
next: browser-limits.md, cli/serve.md, installation.md
---

# Version web

L’[application web](https://u-fetch.herilanto.com/app/) fonctionne entièrement dans votre navigateur : sans compte, et sans serveur qui voie vos données. Une fois ouverte, elle marche hors ligne et s’installe comme une application.

## Où vivent les collections

- **Dans le navigateur** : un stockage privé de ce navigateur. Effacer les données du site le supprime, et la navigation privée ne garde rien : exportez régulièrement vos collections.
- **Dossier de cet ordinateur** (Chrome, Edge) : un vrai dossier, que l’application de bureau peut ouvrir aussi. Le navigateur redemande votre accord à chaque visite, sauf si vous l’accordez pour de bon.

Un seul onglet à la fois peut ouvrir u-fetch.

## Ce que fait la version web

La version web s’en tient à l’essentiel :

- collections et dossiers, requêtes HTTP avec leurs paramètres, en-têtes et body ;
- **authentification** : aucune, Basic, Bearer, clé d’API et OAuth 2 ;
- variables et environnements, réponse, historique, recherche, import et export.

Tout le reste est dans l’[application de bureau](../downloads.md), gratuite : automatisations, scripts et tests, temps réel, GraphQL, gRPC, SOAP, modèles de langage, MCP, tests de charge, capture, plugins, git, matrice d’environnements, inspection de la connexion et réglages avancés. Le bouton **(i)**, en bas à gauche, en rappelle la liste.

Une collection qui se sert de ces fonctions s’ouvre quand même, et rien n’y est perdu :

- un élément d’une autre sorte est marqué « bureau seulement », et son fichier ne change pas ;
- une requête qui a des scripts ou des tests l’annonce, et part sans les exécuter ;
- une requête dont l’authentification manque ici ne part pas, et dit pourquoi.

## Ce qu’un navigateur ne permet pas

Pour lever ces limites sans installer l’application de bureau, reliez la page à l’agent `ufetch serve`, qui tourne sur votre ordinateur, ou à un relais d’équipe.

| Fonction                                                  | Navigateur seul          | Avec un relais | Avec l’agent |
| --------------------------------------------------------- | ------------------------ | -------------- | ------------ |
| API qui n’autorise pas les navigateurs (CORS)             | non                      | oui            | oui          |
| `Cookie`, `Host`, `Origin` et autres en-têtes réservés    | non                      | oui            | oui          |
| Certificats clients, proxys, version HTTP, NTLM, Kerberos | non                      | non            | oui          |
| Temps détaillés                                           | si le serveur l’autorise | partiels       | oui          |

Avec l’agent, la page est l’application complète. Avec un relais, elle reste la version web : le relais ne sert qu’à joindre les API qui refusent les navigateurs. Les deux sont décrits dans [`ufetch serve`](cli/serve.md).

## Secrets

Un navigateur n’a pas de trousseau système : les secrets et les jetons vont dans un coffre chiffré. Vous choisissez sa phrase de passe la première fois, et la retapez à chaque visite. Une phrase de passe perdue ne se retrouve pas.

## Connexion OAuth 2

Le fournisseur renvoie vers `callback.html`, dans le dossier de l’application (`https://u-fetch.herilanto.com/app/callback.html`) : ajoutez cette adresse aux adresses de retour de votre client OAuth.
