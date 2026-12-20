# 19 : Cookies

**Phase** P1 · **Statut** à faire · **Dépend de** 13

## But
Cookie jar par collection (local, jamais commité), alimenté par les réponses, comportement comme Postman ; gestionnaire ; import/export Netscape. Base de `pm.cookies` (plan 26).

## À construire

### Cœur (`crates/uf-exec/src/cookies.rs`)
- Jar propre (pas le moteur de cookies de libcurl, pour pouvoir l'éditer et le partager avec les scripts) : crate `cookie_store` (RFC 6265 : domaine, chemin, `Secure`, `HttpOnly`, `SameSite`, expiration, cookies de session).
- Avant envoi : `Cookie` calculé depuis le jar pour l'URL finale ; après réponse : `Set-Cookie` de chaque réponse (y compris les redirections intermédiaires, via la callback d'en-têtes) ajoutés au jar.
- Désactivable par requête (`settings.cookieJar: false`) et par défaut (`requestDefaults.cookieJar`, plan 09).
- Persistance : table `cookies` de `.ufetch/local.db` (uf-db), chargée à l'ouverture, écrite de façon asynchrone.
- Netscape : `export_netscape(jar) -> String`, `import_netscape(text) -> Jar` (format `cookies.txt`, `#HttpOnly_`).

### IPC et UI
- Commandes : `cookies_list(domain?)`, `cookie_set`, `cookie_delete`, `cookies_clear(domain?)`, `cookies_import(text)`, `cookies_export() -> String`.
- Gestionnaire par domaine (ajout, édition, suppression, vidage). Cookies envoyés et reçus dans le visualiseur (plan 17).

## Backend de test (`tests/server/src/routes/cookies.js`)
`GET /cookies` (renvoie les cookies reçus), `GET /cookies/set?k=v` (pose et redirige vers `/cookies`), `GET /cookies/delete?k` (expire). Tests `node:test`.

## Tests
- Cookie posé par `/cookies/set` renvoyé au même hôte ; pas à un autre hôte (deuxième nom d'hôte : `127.0.0.1` vs `localhost`).
- Aller-retour Netscape sans perte (attributs compris).

## Critères d'acceptation
- [ ] Un cookie posé par `/cookies/set` est renvoyé aux requêtes suivantes du même domaine, pas aux autres.
- [ ] Aller-retour export/import Netscape sans perte.
