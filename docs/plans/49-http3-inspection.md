# 49 : HTTP/3 et inspection bas niveau

**Phase** P3 · **Statut** à faire · **Dépend de** 13, 17

## But
HTTP/3 par un chemin `quinn` + `h3` séparé ; vue bas niveau : octets bruts, trames HTTP/2, détails TLS, réutilisation de connexion.

## À construire

### HTTP/3 (`crates/uf-exec/src/http3.rs`)
- `quinn` + `h3` + `h3-quinn` + rustls (libcurl statique sans QUIC est trop difficile à compiler partout).
- `httpVersion: "3"` par requête ou par défaut (plan 09) ; détection `Alt-Svc` en option (`http3.useAltSvc`).
- Même `ExecEvent` et `ResponseMeta` que le moteur libcurl (timings, headers, body vers `BodyStore`) : l'UI ne voit pas la différence. Auth, variables, scripts identiques (le chemin se branche après la résolution).
- Fonctions non disponibles en HTTP/3 (NTLM, certains proxys) : erreur explicite `http3-unsupported { feature }`.

### Inspection
- Octets bruts envoyés et reçus : callback de debug libcurl (`CURLINFO_DATA_*`, `CURLINFO_SSL_DATA_*` en option) conservée par exécution.
- Trames HTTP/2 : libcurl ne les expose pas ; options : décoder les octets TLS déchiffrés n'est pas possible depuis la callback → utiliser les traces `CURLINFO_TEXT` (nghttp2 verbose) ou un chemin d'inspection dédié avec la crate `h2` en mode instrumenté pour la requête inspectée. **Choisir au début du plan** et noter la décision.
- Détails TLS : chaîne de certificats (`CURLINFO_CERTINFO`), ALPN, version, chiffrement, OCSP stapling si disponible.
- IP résolue, port, connexion réutilisée (`CURLINFO_NUM_CONNECTS`).
- UI : onglet « Inspection » de la réponse (vues octets, trames avec horodatage, TLS).

## Backend de test
- HTTP/2 TLS + ALPN : existe (`HTTPS_PORT`, `TestServer::start_https`).
- HTTP/3 : conteneur Docker local (ex. Caddy ou nginx QUIC) lancé par un test ignoré si Docker est absent ; réévaluer Node au début du plan.

## Critères d'acceptation
- [ ] Une requête HTTP/3 aboutit contre le conteneur local, avec ses timings.
- [ ] La vue des trames HTTP/2 montre la séquence complète d'un échange.
- [ ] La chaîne de certificats affichée correspond au certificat du serveur de test.
