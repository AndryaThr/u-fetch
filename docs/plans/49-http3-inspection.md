# 49 : HTTP/3 et inspection bas niveau

**Phase** P3 · **Statut** fait (Windows ; Linux à vérifier) · **Dépend de** 13, 17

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
- [x] Une requête HTTP/3 aboutit contre un serveur local, avec ses timings. *(serveur `h3` lancé par `crates/uf-exec/tests/http3.rs`, voir les écarts)*
- [x] La vue des trames HTTP/2 montre la séquence complète d'un échange. *(réglages, en-têtes, données et fin de flux, dans l'ordre)*
- [x] La chaîne de certificats affichée correspond au certificat du serveur de test. *(empreintes SHA-256 comparées)*

## Réalisé
- `crates/uf-exec/src/http3.rs` : HTTP/3 par `quinn` et `h3`, avec la réserve de connexions, les redirections, les formulaires, l'envoi de fichiers en flux, la pause d'un lecteur débordé, les délais et l'annulation. La réponse passe par le même `Transfer` que libcurl : événements, décompression, SSE et GraphQL incrémental sont communs.
- `httpVersion: "3"`, ou `useAltSvc: true` avec la version `auto` : l'annonce `Alt-Svc` est suivie, et libcurl reprend la main si le service annoncé ne répond pas en 3 s.
- `http3-unsupported { feature }` : `http://`, proxy, Digest, NTLM, Negotiate.
- `crates/uf-exec/src/inspect.rs` : octets, trames HTTP/2, adresse et port, connexion réutilisée, version et chiffrement TLS, ALPN, certificats. En mémoire seulement, 512 Ko par envoi, 32 envois ; valeurs secrètes et `Basic` masqués.
- UI : onglet « Inspection » de la réponse (`InspectionView.tsx`).

## Décisions et écarts
- Trames HTTP/2 : les traces de libcurl (`curl_global_trace("http/2")`) plutôt qu'un second client `h2`. Ce sont les trames du véritable échange, pas celles d'un rejeu.
- Docker n'étant pas disponible, le serveur HTTP/3 des tests est écrit en Rust avec `quinn` et `h3`, comme le client. Pour ne pas se contenter de la même bibliothèque des deux côtés, le client a été vérifié à la main contre cloudflare-quic.com, google.com et nghttp2.org (24/12/2026).
- `requestDefaults.useAltSvc` et non `http3.useAltSvc` : les réglages d'une requête sont à plat.
- Version et chiffrement TLS : lus dans Schannel sous Windows, dans les traces d'OpenSSL sous Linux (non vérifié). Le chiffrement n'est pas connu en HTTP/3.
- Octets TLS chiffrés (`CURLINFO_SSL_DATA_*`) et OCSP : non montrés.
- UI vérifiée dans jsdom, pas encore dans l'application lancée.
