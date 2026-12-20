# 48 : HTTP/3 et inspection bas niveau

> HTTP/3 par un chemin `quinn`/`h3` séparé, et une vue bas niveau des échanges : octets bruts, trames HTTP/2, détails TLS.

**Phase :** P3 · **Dépend de :** [12](12-editeur-requete-http.md), [16](16-visualiseur-reponse.md)

## HTTP/3
- `quinn` + `h3` (libcurl statique sans QUIC est trop compliqué à compiler partout).
- `httpVersion: 3` par requête ou par défaut ; détection `Alt-Svc` en option.
- Timings et vues de réponse identiques à HTTP/1.1 et HTTP/2.

## Inspection bas niveau
- Vue des **octets bruts** envoyés et reçus.
- **Trames HTTP/2** (HEADERS, DATA, SETTINGS, WINDOW_UPDATE, RST_STREAM…) avec horodatage.
- **Détails TLS** : chaîne de certificats, ALPN, version, chiffrement, OCSP.
- IP résolue, connexion réutilisée ou non.

## Backend de test
HTTP/2 (TLS + ALPN) sur un port dédié ; HTTP/3 : conteneur Docker local (Node n'a pas de serveur HTTP/3 stable), à réévaluer au début du plan ([04](04-backend-de-test.md)).

## Critères d'acceptation
- [ ] Une requête HTTP/3 aboutit contre le conteneur local, avec ses timings.
- [ ] La vue des trames HTTP/2 montre la séquence complète d'un échange.
- [ ] La chaîne de certificats affichée correspond au certificat du serveur de test.
