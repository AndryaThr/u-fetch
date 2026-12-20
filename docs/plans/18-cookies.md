# 18 : Cookies

> Cookie jar par collection et son gestionnaire, compatible avec le comportement de Postman.

**Phase :** P1 · **Dépend de :** [12](12-editeur-requete-http.md)

## Périmètre
- Cookie jar par collection (stocké localement, jamais commité), alimenté par libcurl.
- Désactivable par requête et par défaut (`cookieJar`, plan 08).
- Gestionnaire : liste par domaine, ajout, édition, suppression, vidage.
- Import et export au format **Netscape** (`cookies.txt`).
- Cookies envoyés et reçus visibles dans le visualiseur (plan 16).
- L'API `pm.cookies` (plan 25) s'appuie sur ce jar.

## Backend de test
`/cookies`, `/cookies/set?k=v`, `/cookies/delete?k` ([04](04-backend-de-test.md)).

## Critères d'acceptation
- [ ] Un cookie posé par `/cookies/set` est renvoyé aux requêtes suivantes du même domaine, pas aux autres.
- [ ] Aller-retour export/import Netscape sans perte.
