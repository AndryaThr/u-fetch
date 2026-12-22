# 28 : Authentification avancée

**Phase** P2 · **Statut** fait · **Dépend de** 15, 16

## But
OAuth 2.0 (tous flux, PKCE, refresh), OAuth 1.0a, AWS SigV4, Hawk, EdgeGrid, ASAP, JWT, NTLM, Negotiate, au-dessus du trait `AuthScheme` du plan 16.

## À construire

### Crate `crates/uf-auth` (extraite ici depuis `uf-exec/src/auth/`)
Un module par type, chacun implémente `AuthScheme::apply` après la résolution des variables et des scripts pre-request.

| Type | `auth.type` | Champs principaux | Implémentation |
|---|---|---|---|
| OAuth 2.0 | `oauth2` | `grant` (`authorization_code`, `implicit`, `client_credentials`, `password`, `device_code`), `authUrl`, `tokenUrl`, `clientId`, `clientSecret`, `scope`, `pkce`, `audience`, `tokenName`, `addTo` (header/query) | crate `oauth2` ou implémentation directe sur le moteur HTTP ; navigateur système (crate `open`) + callback sur `127.0.0.1:<port libre>` (petit serveur `tiny_http`) ; refresh automatique avant expiration et sur 401 |
| OAuth 1.0a | `oauth1` | `consumerKey/Secret`, `token/Secret`, `signatureMethod` (HMAC-SHA1/256, RSA-SHA1/256, PLAINTEXT), `realm`, `addTo` | `hmac`, `sha1`, `sha2`, `rsa` |
| AWS SigV4 | `awsv4` | `accessKey`, `secretKey`, `sessionToken`, `region`, `service` | `aws-sigv4` ou implémentation (vecteurs AWS) |
| NTLM | `ntlm` | `username`, `password`, `domain` | libcurl `http_auth(ntlm)` |
| Negotiate/Kerberos | `negotiate` | — | libcurl `http_auth(gssnegotiate)` |
| Hawk | `hawk` | `id`, `key`, `algorithm`, `ext`, `app`, `dlg` | implémentation |
| Akamai EdgeGrid | `edgegrid` | `clientToken`, `clientSecret`, `accessToken`, `baseUrl`, `headersToSign` | implémentation |
| ASAP | `asap` | `issuer`, `audience`, `keyId`, `privateKey`, `algorithm` | `jsonwebtoken` |
| JWT Bearer | `jwt` | `algorithm` (HS/RS/ES/PS), `secret` ou `privateKey`, `payload`, `headerPrefix`, `addTo` | `jsonwebtoken` |

- Ajouter les variantes à `AuthConfig` (plan 16) + corpus canonique + schéma.
- **NTLM** : le build libcurl statique n'a pas NTLM (`feature_ntlm = false`, spike P0). Vérifier les features de `curl-sys` (`ntlm` exige une crypto disponible avec Schannel : tester `static-ssl`/OpenSSL vendu ou activer `CURL_DISABLE_NTLM=OFF`). Documenter la solution dans l'ADR-02 du plan 74.

### Jetons OAuth
- Table `oauth_tokens(collection_id, auth_key, access_token BLOB, refresh_token BLOB, expires_at, scope)` dans `.ufetch/local.db`, chiffrée (clé AES-GCM dans le trousseau, plan 15). Jamais en clair sur disque.
- Gestionnaire de jetons (UI) : liste, détail (claims décodés pour JWT), révocation (`revocationUrl` si fourni), suppression.

## Backend de test (`tests/server/src/routes/oauth.js`, `signatures.js`)
- `/oauth/authorize` (validation automatique, redirection avec `code`), `/oauth/token` (tous les flux, PKCE obligatoire pour `public-client`, jetons à durée `tokenTtlMs`), `/oauth/userinfo`, `/oauth/device/code` + polling, `POST /auth/refresh`.
- Vérification : `/verify/oauth1`, `/verify/sigv4`, `/verify/hawk`, `/verify/jwt`, `/verify/edgegrid` : le serveur recalcule la signature et renvoie 200, ou 401 avec le détail de l'écart.
- NTLM/Kerberos : domaine Samba en conteneur (`tests/samba`), lancé par `cargo xtask e2e` (hors backend).

## Tests
- Vecteurs officiels en tests unitaires : RFC 5849 (OAuth 1), suite AWS SigV4, RFC 7636 (PKCE), vecteurs Hawk, RFC 7515/7518 (JWT).
- Bout en bout : chaque flux OAuth 2 (refresh compris), chaque signature vérifiée par le backend.
- Disque : après un flux OAuth, aucun jeton en clair dans `.ufetch/` (recherche de la chaîne).

## Critères d'acceptation
- [x] Chaque flux OAuth 2 fonctionne de bout en bout contre le backend de test, refresh compris. authorization_code + PKCE, implicite, client_credentials, password et device_code testés ; rotation du refresh token.
- [x] Chaque signature passe les vecteurs officiels et la vérification du backend. Vecteurs OAuth 1, PKCE, AWS, Hawk (spécification), EdgeGrid (client Akamai, 12 cas sur 13) et RFC 7515 A.1 à A.3 ; ASAP n'a pas de vecteur publié, il partage la signature JWT.
- [x] NTLM et Negotiate passent contre le conteneur dédié (`cargo xtask e2e`, POST avec corps). NTLMv2 : sous Windows et sous Linux, mauvais mot de passe refusé. Negotiate : sous Linux, avec un ticket Kerberos.
- [x] Jetons renouvelés avant expiration et après un 401, une seule fois, à l'écran comme dans le runner ; le refus n'est montré que si rien ne le répare.
- [x] Les 15 types s'éditent dans l'onglet Auth, au clavier et dans les trois langues ; les jetons se demandent, se révoquent et s'oublient depuis cet onglet et depuis le gestionnaire de la collection.
- [x] Aucun jeton en clair sur disque. AES-256-GCM avec clé dans le trousseau ; test balayant le fichier SQLite.

## Écarts
- Negotiate n'accepte que Kerberos : libcurl 8.22 y interdit NTLM (`!ntlm` dans `spnego_sspi.c`), alors que des versions plus anciennes, dont le `curl.exe` 8.16 de Windows, l'acceptent. Un serveur qui ne parle que NTLM demande le type NTLM.
- Negotiate sous Windows n'est pas vérifié : SSPI n'obtient un ticket que sur une machine reliée au domaine. À essayer sur un tel poste.
- Sous Linux, Negotiate était absent de libcurl : la feature `spnego` l'ajoute (glibc seulement). Elle demande `libkrb5-dev` à la compilation et `libgssapi-krb5-2` à l'exécution, déjà requis par libsoup 3. Le CLI musl du plan 34 ne l'aura pas.
- Le serveur de retour est écrit avec la bibliothèque standard (`uf-core::oauth`), sans `tiny_http` ; seules des adresses `http(s)` sont ouvertes dans le navigateur.
- Un vecteur EdgeGrid publié (« POST inside limit ») est écarté : sa signature ne correspond à aucune troncature du corps, et « Post uses passed-max-body », même requête, est vérifié.
- OAuth 1 : `addTo` n'est pas proposé, la signature part toujours dans l'en-tête.
- L'import Postman garde les authentifications avancées telles quelles, sans les convertir : elles sont à ressaisir.
- L'auth d'un dossier se définit encore dans son `_folder.yaml` ; l'onglet Auth d'une requête qui en hérite obtient et révoque son jeton.
- JWT : un préfixe vide (jeton envoyé seul) s'écrit dans le fichier (`headerPrefix: ""`) ; vider le champ de l'onglet remet `Bearer`.
