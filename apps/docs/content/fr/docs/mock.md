---
summary: Répondez à la place d’une API qui n’existe pas encore, depuis les exemples de vos requêtes ou une description OpenAPI. Seul cet ordinateur peut l’appeler.
badge: desktop
next: cli/mock.md, import-export.md, scripts.md
---

# Serveur de mock

Le serveur de mock répond à la place d’une API qui n’existe pas encore, ou que vous ne voulez pas appeler. Il n’écoute que sur cet ordinateur.

1. Enregistrez des exemples dans vos requêtes, ou liez une spécification OpenAPI à la collection.
2. Dans un terminal, lancez [`ufetch mock --collection <dossier>`](cli/mock.md).
3. Mettez son adresse dans `baseUrl`, dans un environnement.

## Ce qu’il répond

Dans cet ordre : une règle de `mocks/*.mock.yaml`, un exemple de la requête correspondante, puis une réponse générée d’après la spécification.

Une règle reconnaît la méthode, le chemin, les paramètres, les en-têtes ou une valeur du corps, et construit la réponse à partir de la requête :

```yaml
format: 1
id: 01JFQ43A1B2C3D4E5F6G7H8J9K
name: Créer un utilisateur
match:
  method: POST
  path: /users
  body: $.name
respond:
  status: 201
  body: '{"id": "{{$guid}}", "name": "{{request.body.$.name}}"}'
```

## Des pannes voulues

`chaos` ajoute une latence, répond par une erreur à une part des requêtes, ou coupe la connexion. Servez-vous-en pour vérifier que votre programme supporte un serveur lent ou en panne.

## Temps réel

Une règle peut aussi décrire un serveur WebSocket, SSE ou Socket.IO : réponses aux messages, messages périodiques, ou rejeu d’une session enregistrée.

Le même serveur se lance en ligne de commande, et peut enregistrer une vraie API : voir [`ufetch mock`](cli/mock.md).
