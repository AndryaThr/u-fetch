# 50 : Client MCP

> Tester un serveur MCP comme on teste une API : connexion en stdio ou HTTP streamable, listing et appel des tools, resources et prompts.

**Phase :** P3 · **Dépend de :** [40](40-moteur-temps-reel.md)

## Périmètre
- Fichier `*.mcp.yaml` : transport (stdio avec commande et arguments, ou HTTP streamable avec URL, headers, auth), version du protocole.
- Listing des **tools**, **resources** et **prompts** du serveur, avec leur schéma.
- Appel d'un tool avec un formulaire généré depuis son JSON Schema ; lecture d'une resource ; rendu d'un prompt.
- Journal des messages JSON-RPC (plan 40), corrélation automatique.
- Étapes `mcp:` dans les automatisations ; tests sur les résultats.
- Un serveur lancé en stdio est un processus local que l'utilisateur a configuré explicitement ; il est arrêté à la fermeture.

## Backend de test
Serveur MCP factice (tools, resources, prompts ; stdio et HTTP streamable) ([04](04-backend-de-test.md)).

## Critères d'acceptation
- [ ] Listing et appel des trois types d'éléments contre le serveur factice, dans les deux transports.
- [ ] Aucun processus stdio orphelin après fermeture.
