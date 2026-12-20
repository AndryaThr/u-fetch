# 61 : Proxy de capture

**Phase** P5 · **Statut** à faire · **Dépend de** 22, 41

## But
Proxy MITM local : capturer le trafic d'un navigateur, d'une app ou d'un émulateur et transformer les échanges choisis en requêtes de collection (remplace Interceptor, Charles, Fiddler).

## À construire
- Crate `crates/uf-proxy` : `hudsucker` ; HTTP/1.1, HTTP/2, WebSocket, SSE. Écoute `127.0.0.1` par défaut.
- CA générée par machine (`rcgen`), clé privée dans le trousseau (plan 15) ; certificats par hôte générés à la volée et mis en cache.
- Installation de la CA dans le magasin système **uniquement sur action explicite** (Windows : magasin utilisateur `Root` via `certutil -user -addstore` ou API ; Linux : `/usr/local/share/ca-certificates` + `update-ca-certificates` avec élévation, et NSS `certutil` pour les navigateurs) ; désinstallation en un clic.
- Capture : liste en direct virtualisée, filtres (hôte, méthode, statut, contenu), détail avec le visualiseur (plan 17) ; stockage temporaire des bodies comme le `BodyStore`.
- Conversion : HTTP → `.req.yaml` ; GraphQL détecté (`query` dans le body JSON) → `.gql.yaml` ; enveloppe SOAP → `.soap.yaml` ; WebSocket/SSE → `.ws.yaml`/`.sse.yaml` avec messages enregistrés.
- Export HAR de la capture (plan 22).
- Paramètres « Proxy de capture » (plan 09) : port, hôtes ignorés, taille max des bodies.

## Backend de test (`tests/server/src/routes/pages.js`)
Pages HTML statiques qui appellent l'API (XHR, `fetch`, WebSocket).

## Tests
- Playwright (Chromium) configuré avec le proxy et la CA de test (contexte isolé, sans toucher au magasin système) : tous les appels des pages capturés et convertibles.
- CA : aucune installation sans action explicite ; désinstallation qui la retire (test sur magasin utilisateur Windows ; Linux en conteneur).

## Critères d'acceptation
- [ ] Un navigateur piloté (Playwright) à travers le proxy : tous les appels des pages de test sont capturés et convertibles.
- [ ] Aucune CA installée sans action explicite ; la désinstallation la retire du magasin.
