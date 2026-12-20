# Référence : parité avec Postman, innovations, hors périmètre

> Où chaque fonction de Postman est traitée, quelles fonctions u-fetch ajoute, et ce qui est exclu volontairement. Pour chaque fonction de Postman, on vise au minimum la parité de comportement ; les fonctions cloud sont remplacées par un équivalent local.

## 1. Parité avec Postman

| Domaine Postman | Fonctions | Plan(s) |
|---|---|---|
| Requêtes HTTP | Méthodes (y compris personnalisées), params et path params, headers, tous les bodies, réglages par requête | [12](12-editeur-requete-http.md) |
| Réponse | Pretty, Raw, Preview, Hex, headers, cookies, taille, timings en cascade, enregistrement dans un fichier ou comme exemple | [16](16-visualiseur-reponse.md) |
| Historique | Recherche, filtres, rejeu | [17](17-historique.md) |
| Variables | Portées, valeur initiale et courante, dynamiques `$random*`, résolution visible | [13](13-variables-environnements.md) |
| Secrets / Vault | Trousseau de l'OS, secrets d'équipe `age` | [14](14-secrets.md) |
| Authentification | No auth, inherit, API Key, Bearer, Basic, Digest | [15](15-auth-base.md) |
| | OAuth 2.0 et 1.0a, SigV4, NTLM, Negotiate, Hawk, EdgeGrid, ASAP, JWT | [27](27-auth-avancee.md) |
| Certificats, proxy | mTLS, CA, proxys HTTP/HTTPS/SOCKS5 | [28](28-certificats-proxy.md) |
| Cookies | Cookie jar et gestionnaire, Netscape | [18](18-cookies.md) |
| Scripts | Pre-request, post-response, `pm.*`, bibliothèques du sandbox, Package Library, console | [25](25-scripts-pm.md) |
| Tests | Résultats, snippets | [26](26-tests-assertions.md) |
| Visualizer | `pm.visualizer` | [58](58-visualizer.md) |
| Collection Runner, Newman | Runner, rapports, `ufetch run` | [29](29-runner.md), [33](33-cli-profils.md) |
| Flows | Automatisations, puis éditeur visuel | [30](30-automatisations-etapes.md), [31](31-automatisations-boucles.md), [32](32-automatisations-pagination-sorties.md), [57](57-flows.md) |
| GraphQL | Requêtes, schéma, autocomplétion ; puis explorateur, subscriptions… | [19](19-graphql-base.md), [44](44-graphql-avance.md) |
| SOAP | Brut ; puis WSDL, XSD, WS-Security | [12](12-editeur-requete-http.md), [45](45-soap-complet.md) |
| WebSocket, Socket.IO, SSE | Requêtes temps réel | [40](40-moteur-temps-reel.md), [41](41-websocket.md), [42](42-sse.md), [43](43-socketio.md) |
| gRPC, MQTT | | [46](46-grpc.md), [47](47-mqtt.md) |
| HTTP/2, HTTP/3 | | [12](12-editeur-requete-http.md), [48](48-http3-inspection.md) |
| Requêtes IA, MCP | LLM ; client MCP | [49](49-requetes-llm.md), [50](50-client-mcp.md) |
| Spec Hub / API Builder | Éditeur OpenAPI/AsyncAPI, linting, synchronisation | [52](52-openapi-spec.md) |
| Mock servers | Mock local | [54](54-serveur-mock.md) |
| Monitors | Planificateur local + recettes CI | [56](56-planificateur.md) |
| Documentation | Site statique généré | [55](55-documentation-api.md) |
| Génération de code | curl, fetch, Python ; puis tous les langages | [22](22-generation-code.md) |
| Interceptor | Proxy de capture | [60](60-proxy-capture.md) |
| Performance testing | Moteur de charge | [61](61-moteur-charge.md) |
| Import / export | Postman, Insomnia, Bruno, OpenAPI, HAR, cURL ; puis les autres | [21](21-import-export-socle.md), [34](34-import-export-etendu.md) |
| Workspaces d'équipe, fork, PR | Un dépôt git par collection, gestionnaire de collections, gestionnaire git | [10](10-gestionnaire-collections.md), [20](20-git-base.md), [36](36-git-gestionnaire-avance.md) |
| Recherche globale | Recherche ; puis remplacement | [11](11-arbre-collection.md) |
| Ergonomie | Onglets, palette, raccourcis, thèmes, polices, langues, paramètres | [07](07-identite-visuelle.md), [08](08-parametres.md), [09](09-schemas-couleurs.md), [06](06-i18n.md) |

## 2. Innovations

| # | Innovation | Plan |
|---|---|---|
| 1 | Résolution de variables visible et lint de la collection | [13](13-variables-environnements.md) |
| 2 | Historique avec rejeu | [17](17-historique.md) |
| 3 | Diff de réponses | [38](38-comparaison-reponses.md) |
| 4 | Matrice d'environnements | [38](38-comparaison-reponses.md) |
| 5 | Mode watch | [39](39-mode-watch.md) |
| 6 | Visualiseur de gros volumes (JSONPath, jq, vue tableau) | [16](16-visualiseur-reponse.md) |
| 7 | Assertions en un clic | [26](26-tests-assertions.md) |
| 8 | Inférence de schéma et contrats | [53](53-contrats-schemas.md) |
| 9 | Tests par snapshot | [26](26-tests-assertions.md) |
| 10 | Synchronisation OpenAPI dans les deux sens | [52](52-openapi-spec.md) |
| 11 | Automatisations et Flows en texte | [30](30-automatisations-etapes.md), [57](57-flows.md) |
| 12 | Mock intelligent (chaos, enregistrer puis rejouer, temps réel) | [54](54-serveur-mock.md) |
| 13 | Proxy de capture | [60](60-proxy-capture.md) |
| 14 | Moteur de charge natif | [61](61-moteur-charge.md) |
| 15 | Inspection bas niveau | [48](48-http3-inspection.md) |
| 16 | Diff et merge sémantiques | [35](35-diff-merge-semantiques.md) |
| 17 | Garde-fou anti-secrets | [37](37-scan-secrets.md) |
| 18 | Secrets d'équipe chiffrés | [14](14-secrets.md) |
| 19 | u-fetch comme serveur MCP | [51](51-serveur-mcp.md) |
| 20 | Assistant IA local | [62](62-assistant-ia.md) |
| 21 | Plugins WASM sandboxés | [63](63-plugins-wasm.md) |
| 22 | Corrélation requête/réponse temps réel | [40](40-moteur-temps-reel.md) |
| 23 | Gestionnaire git intégré avec git graph | [20](20-git-base.md), [36](36-git-gestionnaire-avance.md) |
| 24 | Version web identique, synchronisée avec un dépôt au choix | [65](65-web-socle.md), [66](66-web-agent.md), [67](67-web-git.md) |

## 3. Hors périmètre (assumé)

| Exclu | Raison / alternative |
|---|---|
| Synchronisation cloud propriétaire, comptes | Contraire au principe local d'abord ; git le remplace |
| API Network public de Postman | Les collections publiques s'importent depuis un fichier ou une URL |
| Monitors hébergés | Planificateur local et CI |
| Télémétrie et analytics | Aucune, même anonyme |
| macOS | Cibles : Windows et Linux ; le code reste portable |
| Relais public pour la version web | Agent local ou relais auto-hébergé par l'équipe, jamais un service du projet |

## 4. Pistes après la version web (non engagées)
macOS ; interface terminal (TUI) au-dessus d'`uf-core` ; extension VS Code ; partage en pair à pair chiffré, sans serveur.
