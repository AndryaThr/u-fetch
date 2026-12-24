# 61 : Proxy de capture

**Phase** P5 · **Statut** fait, sauf un critère à vérifier sur la machine de l'utilisateur · **Dépend de** 22, 41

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
- [x] Un navigateur piloté (Playwright) à travers le proxy : tous les appels des pages de test sont capturés et convertibles. *(`crates/uf-proxy/tests/browser.rs`, Chrome sans fenêtre, en HTTPS/HTTP 2 et en HTTP)*
- [ ] Aucune CA installée sans action explicite ; la désinstallation la retire du magasin. *(première moitié vérifiée : `the_authority_is_kept_and_never_installed_by_itself` et la confirmation de l'écran. L'installation puis le retrait réels modifient le magasin du système : `the_system_store_gets_and_loses_the_authority` est écrit mais `#[ignore]`, à lancer avec l'accord de l'utilisateur)*

## Réalisé
- `crates/uf-proxy` : `ca` (autorité par machine, clé au trousseau, installation et retrait), `journal` (10 000 échanges au plus, bodies en fichiers, filtres, HAR), `server` (`hudsucker` sur la boucle locale), `websocket` (relais propre au projet).
- `uf-convert::har` reconnaît GraphQL, SOAP, SSE et WebSocket (`_webSocketMessages`, comme Chrome) ; les en-têtes d'identification deviennent des variables secrètes et disparaissent aussi des exemples de réponse.
- Tauri : `apps/desktop/src-tauri/src/capture.rs`. Écran `packages/ui/src/capture/CaptureDialog.tsx` : liste virtualisée, filtres, détail, import, export HAR, autorité.
- Paramètres `captureProxy` : `port`, `ignoreHosts`, `maxBodyMb`. Guide `apps/docs/content/*/docs/capture.md`.
- Backend de test : `GET /pages/calls`, et `tools/browse.js` qui ouvre une page dans un navigateur sans fenêtre.

## Décisions et écarts
- Capture → HAR → import existant : un seul chemin de conversion, avec son aperçu.
- Relais WebSocket écrit ici : celui de `hudsucker` 0.25 annonce au serveur la compression du navigateur sans savoir la lire (la connexion se coupe au premier message), ne renvoie pas le sous-protocole choisi et accepte avant d'avoir joint le serveur.
- La capture est effacée du disque à la fermeture, et au démarrage suivant après un plantage.
- Le test donne au navigateur l'empreinte de l'autorité (`--ignore-certificate-errors-spki-list`) : aucun magasin n'est touché. Il est ignoré sans navigateur installé, sauf en CI (`CI`), où c'est un échec.
- Limites : body binaire de requête absent du HAR, proxy amont de l'application non suivi, HTTP/3 non capturé.
