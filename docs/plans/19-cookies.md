# 19 : Cookies

**Phase** P1 · **Statut** fait (Windows ; Linux et app lancée à vérifier) · **Dépend de** 13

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
- [x] Un cookie posé par `/cookies/set` est renvoyé aux requêtes suivantes du même domaine, pas aux autres. Tests `uf-exec` (jar) et `set_cookie_from_redirect_is_collected_and_sent_back`.
- [x] Aller-retour export/import Netscape sans perte. Test `netscape_roundtrip_keeps_attributes` (Secure, HttpOnly, domaine, chemin, expiration).
## Écarts (implémentation)
- `uf-exec::cookies::CookieJar` encapsule `cookie_store` 0.22 (RFC 6265, domaine, chemin, Secure, HttpOnly, SameSite, expiration, session). `header_for(url)`, `ingest(url, set_cookies)`, `list`, `set`, `delete`, `clear`, `to_json`/`from_json`, `export_netscape`/`import_netscape`.
- `ResponseMeta.set_cookies` collecte tous les `Set-Cookie`, redirections comprises ; `response_send` ingère ces en-têtes avec l'URL finale. Limite : un `Set-Cookie` d'une redirection vers un autre hôte est rattaché à l'URL finale (chemin/domaine).
- Persistance par collection : migration locale 3, table `cookies` (une ligne JSON du `CookieStore`) dans `.ufetch/local.db`. Le jar est dans le cache local jamais commité ; enregistrement depuis le thread de post-traitement après la réponse, et synchrone pour les mutations du gestionnaire.
- Envoi : si `settings.cookieJar` (défaut vrai) et trousseau non vide, l'en-tête `Cookie` est ajouté/fusionné à la requête rendue avant `resolve`. `cookieJar: false` n'ajoute rien et n'enregistre pas les `Set-Cookie`.
- IPC : `cookies_list`, `cookie_set`, `cookie_delete`, `cookies_clear`, `cookies_import`, `cookies_export`. UI : dialogue Cookies depuis la collection (liste, filtre par domaine, ajout, suppression, vidage, import/export Netscape).
- Netscape ne représente pas `SameSite` (perdu à l'import/export) ; les autres attributs sont conservés. Le visualiseur affiche les `Set-Cookie` reçus (`meta.setCookies`).
- Tests : jar (domaine même hôte / hôte différent), aller-retour Netscape et JSON, routes node `/cookies`, `/cookies/set`, `/cookies/delete`, intégration libcurl sur redirection.
