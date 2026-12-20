# 16 : Authentification de base

**Phase** P1 · **Statut** fait (Windows ; Linux et app lancée à vérifier) · **Dépend de** 13, 14

## But
No auth, Inherit, API Key, Bearer, Basic, Digest ; héritage collection → dossier → requête avec provenance ; appliquée après la résolution des variables. Base du trait `AuthScheme` réutilisé par le plan 28 et les plugins (64).

## Format disque
`auth.type` + champs du type (actuellement conservés comme clés inconnues de `uf_model::collection::Auth`). Typer :
```yaml
auth: { type: none }
auth: { type: inherit }
auth: { type: apikey, key: X-Api-Key, value: "{{apiKey}}", in: header }   # in: header | query
auth: { type: bearer, token: "{{token}}", prefix: Bearer }                # prefix facultatif
auth: { type: basic, username: "{{user}}", password: "{{pass}}" }
auth: { type: digest, username: …, password: … }
```
Modèle : remplacer `Auth { kind }` par un enum interne (`AuthConfig::{None, Inherit, ApiKey{..}, Bearer{..}, Basic{..}, Digest{..}, Other(Map)}`) qui garde les types inconnus intacts (`Other`). Corpus canonique + schéma (`oneOf` par `type`).

## À construire

### Cœur (`crates/uf-exec/src/auth/` ; extraire en `crates/uf-auth` au plan 28)
- `trait AuthScheme { fn apply(&self, req: &mut ResolvedRequest, ctx: &AuthContext) -> Result<(), CoreError>; }`, un module par type.
- API Key : header ou query. Bearer : `Authorization: <prefix> <token>`. Basic : base64. Digest : options libcurl natives (`http_auth(Auth::new().digest(true))`, `username`, `password`).
- `effective_auth(collection, item) -> (AuthConfig, Provenance { item_id, path })` : remonte `inherit` jusqu'au premier `_folder.yaml` qui définit une auth ; racine sans auth = `none`.
- Ordre : variables rendues (plan 14) **puis** `apply`.
- Marquer les headers d'auth dont la valeur vient d'un secret pour le masquage (plan 15).

### UI
- Onglet Auth de l'éditeur (plan 13) : sélecteur de type, formulaire par type, auth effective et provenance quand `inherit` (« Basic ← dossier *users* »).

## Backend de test (`tests/server/src/routes/auth.js`)
`/basic-auth/:user/:pass`, `/bearer` (jeton attendu : `test-token` ou un jeton de `/auth/login`), `/api-key` (`test-api-key`, header `X-Api-Key` ou query `api_key`), `/digest-auth/:user/:pass` (qop auth, MD5). 401 + `WWW-Authenticate` sinon. Tests `node:test`.

## Tests
- Intégration : chaque type → 200 ; mauvais identifiant → 401.
- Héritage sur 3 niveaux (collection → dossier → requête) et provenance.

## Critères d'acceptation
- [x] Chaque type passe contre sa route du backend de test ; un mauvais identifiant donne 401. `uf-exec/tests/http.rs` et `tests/server/test/auth.test.js`.
- [x] L'héritage sur trois niveaux est correct et la provenance affichée. `uf-core/tests/auth.rs` (requête, dossiers, collection) + onglet Auth.
## Écarts (implémentation)
- `AuthConfig` remplace `Auth { kind }` : variantes typées + `Other(Map)` pour les types inconnus. Les clés inconnues à l'intérieur d'un type connu sont ignorées ; seul `Other` est conservé tel quel.
- Champs requis par type dans le schéma `oneOf` (`token`, `key`/`value`, `username`/`password`) ; `in` vaut `header` par défaut. Corpus canonique : `_folder.yaml` (bearer) et `collection/users/api-key.req.yaml`.
- `AuthScheme` vit dans `uf-exec::auth` (à extraire en `uf-auth` au plan 28). Digest utilise libcurl (`CURLOPT_HTTPAUTH` digest + username/password) ; Basic est encodé en base64 maison.
- `effective` calcule l'auth héritée et sa provenance (`AuthProvenance { item_id, path }`) ; `resolve()` applique les schémas après le rendu des variables. Commande `request_auth` pour l'UI.
- `Other` sans schéma connu et `inherit` sans parent : aucune auth appliquée ; le lint émet `auth-inherit-missing`.
- Le marquage des en-têtes d'auth issus d'un secret pour le masquage (plan 15) n'est pas branché.
