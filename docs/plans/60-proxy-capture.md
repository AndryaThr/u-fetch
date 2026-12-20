# 60 : Proxy de capture

> Proxy MITM local : enregistrer le trafic d'un navigateur, d'une app mobile ou d'un émulateur, et transformer les échanges choisis en requêtes de collection. Remplace Postman Interceptor, Charles ou Fiddler.

**Phase :** P5 · **Dépend de :** [21](21-import-export-socle.md), [40](40-moteur-temps-reel.md)

## Périmètre
- `hudsucker` (crate `uf-proxy`) ; HTTP/1.1, HTTP/2, WebSocket, SSE.
- **CA générée par machine**, clé privée dans le trousseau ; installation dans le magasin système **uniquement sur action explicite**, désinstallation en un clic.
- Liste des échanges en direct (virtualisée), filtres par hôte, méthode, statut, contenu ; détail requête/réponse avec le visualiseur.
- Conversion en requêtes : HTTP → `.req.yaml` ; GraphQL détecté → `.gql.yaml` ; enveloppe SOAP → `.soap.yaml` ; trames WebSocket et flux SSE → `.ws.yaml` / `.sse.yaml` avec messages enregistrés.
- Export HAR de la capture.
- Écoute sur `127.0.0.1` par défaut ; paramètres « Proxy de capture » (plan 08).

## Backend de test
Pages HTML qui appellent l'API (XHR, fetch, WebSocket) ([04](04-backend-de-test.md)).

## Critères d'acceptation
- [ ] Un navigateur piloté (Playwright) à travers le proxy : tous les appels des pages de test sont capturés et convertibles.
- [ ] Aucune CA installée sans action explicite ; la désinstallation la retire du magasin.
