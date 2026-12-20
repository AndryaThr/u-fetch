# Référence : parité avec Postman, innovations, hors périmètre

> Où chaque fonction de Postman est traitée, quelles fonctions u-fetch ajoute, et ce qui est exclu volontairement. Pour chaque fonction de Postman, on vise au minimum la parité de comportement ; les fonctions cloud sont remplacées par un équivalent local.

## 1. Parité avec Postman

| Domaine Postman | Fonctions | Plan(s) |
|---|---|---|
| Requêtes HTTP | Méthodes (y compris personnalisées), params et path params, headers, tous les bodies, réglages par requête | [13](13-editeur-requete-http.md) |
| Réponse | Pretty, Raw, Preview, Hex, headers, cookies, taille, timings en cascade, enregistrement dans un fichier ou comme exemple | [17](17-visualiseur-reponse.md) |
| Historique | Recherche, filtres, rejeu | [18](18-historique.md) |
| Variables | Portées, valeur initiale et courante, dynamiques `$random*`, résolution visible | [14](14-variables-environnements.md) |
| Secrets / Vault | Trousseau de l'OS, secrets d'équipe `age` | [15](15-secrets.md) |
| Authentification | No auth, inherit, API Key, Bearer, Basic, Digest | [16](16-auth-base.md) |
| | OAuth 2.0 et 1.0a, SigV4, NTLM, Negotiate, Hawk, EdgeGrid, ASAP, JWT | [28](28-auth-avancee.md) |
| Certificats, proxy | mTLS, CA, proxys HTTP/HTTPS/SOCKS5 | [29](29-certificats-proxy.md) |
| Cookies | Cookie jar et gestionnaire, Netscape | [19](19-cookies.md) |
| Scripts | Pre-request, post-response, `pm.*`, bibliothèques du sandbox, Package Library, console | [26](26-scripts-pm.md) |
| Tests | Résultats, snippets | [27](27-tests-assertions.md) |
| Visualizer | `pm.visualizer` | [59](59-visualizer.md) |
| Collection Runner, Newman | Runner, rapports, `ufetch run` | [30](30-runner.md), [34](34-cli-profils.md) |
| Flows | Automatisations, puis éditeur visuel | [31](31-automatisations-etapes.md), [32](32-automatisations-boucles.md), [33](33-automatisations-pagination-sorties.md), [58](58-flows.md) |
| GraphQL | Requêtes, schéma, autocomplétion ; puis explorateur, subscriptions… | [20](20-graphql-base.md), [45](45-graphql-avance.md) |
| SOAP | Brut ; puis WSDL, XSD, WS-Security | [13](13-editeur-requete-http.md), [46](46-soap-complet.md) |
| WebSocket, Socket.IO, SSE | Requêtes temps réel | [41](41-moteur-temps-reel.md), [42](42-websocket.md), [43](43-sse.md), [44](44-socketio.md) |
| gRPC, MQTT | | [47](47-grpc.md), [48](48-mqtt.md) |
| HTTP/2, HTTP/3 | | [13](13-editeur-requete-http.md), [49](49-http3-inspection.md) |
| Requêtes IA, MCP | LLM ; client MCP | [50](50-requetes-llm.md), [51](51-client-mcp.md) |
| Spec Hub / API Builder | Éditeur OpenAPI/AsyncAPI, linting, synchronisation | [53](53-openapi-spec.md) |
| Mock servers | Mock local | [55](55-serveur-mock.md) |
| Monitors | Planificateur local + recettes CI | [57](57-planificateur.md) |
| Documentation | Site statique généré | [56](56-documentation-api.md) |
| Génération de code | curl, fetch, Python ; puis tous les langages | [23](23-generation-code.md) |
| Interceptor | Proxy de capture | [61](61-proxy-capture.md) |
| Performance testing | Moteur de charge | [62](62-moteur-charge.md) |
| Import / export | Postman, Insomnia, Bruno, OpenAPI, HAR, cURL ; puis les autres | [22](22-import-export-socle.md), [35](35-import-export-etendu.md) |
| Workspaces d'équipe, fork, PR | Un dépôt git par collection, gestionnaire de collections, gestionnaire git | [11](11-gestionnaire-collections.md), [21](21-git-base.md), [37](37-git-gestionnaire-avance.md) |
| Recherche globale | Recherche ; puis remplacement | [12](12-arbre-collection.md) |
| Ergonomie | Onglets, palette, raccourcis, thèmes, polices, langues, paramètres | [07](07-identite-visuelle.md), [09](09-parametres.md), [10](10-schemas-couleurs.md), [06](06-i18n.md) |

## 2. Innovations

| # | Innovation | Plan |
|---|---|---|
| 1 | Résolution de variables visible et lint de la collection | [14](14-variables-environnements.md) |
| 2 | Historique avec rejeu | [18](18-historique.md) |
| 3 | Diff de réponses | [39](39-comparaison-reponses.md) |
| 4 | Matrice d'environnements | [39](39-comparaison-reponses.md) |
| 5 | Mode watch | [40](40-mode-watch.md) |
| 6 | Visualiseur de gros volumes (JSONPath, jq, vue tableau) | [17](17-visualiseur-reponse.md) |
| 7 | Assertions en un clic | [27](27-tests-assertions.md) |
| 8 | Inférence de schéma et contrats | [54](54-contrats-schemas.md) |
| 9 | Tests par snapshot | [27](27-tests-assertions.md) |
| 10 | Synchronisation OpenAPI dans les deux sens | [53](53-openapi-spec.md) |
| 11 | Automatisations et Flows en texte | [31](31-automatisations-etapes.md), [58](58-flows.md) |
| 12 | Mock intelligent (chaos, enregistrer puis rejouer, temps réel) | [55](55-serveur-mock.md) |
| 13 | Proxy de capture | [61](61-proxy-capture.md) |
| 14 | Moteur de charge natif | [62](62-moteur-charge.md) |
| 15 | Inspection bas niveau | [49](49-http3-inspection.md) |
| 16 | Diff et merge sémantiques | [36](36-diff-merge-semantiques.md) |
| 17 | Garde-fou anti-secrets | [38](38-scan-secrets.md) |
| 18 | Secrets d'équipe chiffrés | [15](15-secrets.md) |
| 19 | u-fetch comme serveur MCP | [52](52-serveur-mcp.md) |
| 20 | Assistant IA local | [63](63-assistant-ia.md) |
| 21 | Plugins WASM sandboxés | [64](64-plugins-wasm.md) |
| 22 | Corrélation requête/réponse temps réel | [41](41-moteur-temps-reel.md) |
| 23 | Gestionnaire git intégré avec git graph | [21](21-git-base.md), [37](37-git-gestionnaire-avance.md) |
| 24 | Version web identique, synchronisée avec un dépôt au choix | [66](66-web-socle.md), [67](67-web-agent.md), [68](68-web-git.md) |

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
