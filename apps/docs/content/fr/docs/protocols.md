---
summary: GraphQL, WebSocket, SSE, Socket.IO, MQTT, gRPC, SOAP, modèles de langage et MCP partagent variables, authentification et historique avec les requêtes HTTP.
badge: desktop
next: requests.md, authentication.md, mock.md
---

# Protocoles

Choisissez le type en créant une requête. Chaque type a sa propre extension de fichier, et partage variables, authentification et scripts avec les autres.

## GraphQL

Écrivez la requête, les variables et le nom de l’opération. Le schéma vient du serveur (introspection) ou d’un fichier SDL de la collection ; il donne la complétion et contrôle les réponses. Les abonnements passent par WebSocket ou SSE, et les fichiers par `multipart`.

## SOAP

Importez un WSDL pour obtenir une requête par opération, avec une enveloppe d’exemple. Les réponses s’affichent en arbre ; une Fault fait échouer la requête, sauf si vous l’acceptez. WS-Security (nom d’utilisateur, horodatage, signature, chiffrement, SAML), WS-Addressing et les pièces jointes sont pris en charge.

## WebSocket

Enregistrez des messages, envoyez-les à la main ou à l’ouverture de la connexion, et suivez l’échange dans le journal. La connexion peut se rétablir seule. Les sous-protocoles, STOMP et JSON-RPC sont pris en charge.

## Server-sent events

Toute requête qui répond en `text/event-stream` montre ses événements à mesure qu’ils arrivent. Une requête `.sse.yaml` peut ne garder que certains types d’événements, et mettre bout à bout les fragments d’un texte.

## Socket.IO

Versions 2, 3 et 4 du protocole, avec acquittements, namespaces et le parser MessagePack.

## gRPC

Les méthodes viennent d’un fichier `.proto` ou de la réflexion du serveur. Les quatre sortes d’appels sont prises en charge, avec métadonnées, échéances et détail du statut.

## MQTT

Versions 3.1.1 et 5, par TCP, TLS ou WebSocket, avec abonnements, messages conservés, qualité de service et dernières volontés.

## MCP

Testez un serveur Model Context Protocol : outils, ressources et prompts. Un serveur lancé comme programme sur votre ordinateur demande l’approbation de la collection, car c’est le fichier qui choisit le programme.

## Modèles de langage

Envoyez une conversation à OpenAI, Anthropic, Ollama ou une API compatible avec OpenAI. La réponse s’affiche à mesure, avec ses tokens et un coût estimé. Un outil demandé par le modèle n’est jamais exécuté.

## Versions de HTTP

HTTP/1.1, HTTP/2 et HTTP/3. Par défaut, la meilleure version annoncée par le serveur est utilisée.
