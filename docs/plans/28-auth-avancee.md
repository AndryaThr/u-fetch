# 28 : Authentification avancée

> OAuth 2.0 et 1.0a, signatures (AWS SigV4, Hawk, EdgeGrid, ASAP, JWT) et auth Windows (NTLM, Negotiate), au-dessus du trait `AuthScheme` du plan [16](16-auth-base.md).

**Phase :** P2 · **Dépend de :** [15](15-secrets.md), [16](16-auth-base.md)

## Périmètre
| Type | Détail |
|---|---|
| **OAuth 2.0** | Authorization Code (+ **PKCE**), Implicit, Client Credentials, Password, Device Code ; **refresh automatique** ; navigateur système avec callback sur `localhost` ; gestionnaire de jetons (liste, détail, révocation) ; jetons stockés chiffrés (plan 15) |
| OAuth 1.0a | HMAC-SHA1/256, RSA-SHA1/256, PLAINTEXT |
| AWS Signature v4 | Dont STS session token |
| NTLM, Negotiate/Kerberos | Natifs via libcurl |
| Hawk, Akamai EdgeGrid, ASAP (Atlassian), JWT Bearer | Signature HS/RS/ES/PS |

- Crate `uf-auth` (un module par type), extraite quand ce plan arrive.
- Signatures calculées **après** la résolution des variables et des scripts pre-request.
- Les vecteurs de test officiels (RFC, AWS, OAuth) sont des tests unitaires.

## Backend de test
OAuth 2 (`/oauth/authorize` à validation automatique, `/oauth/token` tous flux, `/oauth/userinfo`), `POST /auth/refresh`, vérification OAuth 1.0a, SigV4, Hawk, JWT, EdgeGrid : le serveur recalcule la signature et renvoie 200 ou 401 avec le détail de l'écart ([04](04-backend-de-test.md)). NTLM et Kerberos : conteneur Docker dédié (Samba), lancé en local par `cargo xtask e2e`.

## Critères d'acceptation
- [ ] Chaque flux OAuth 2 fonctionne de bout en bout contre le backend de test, refresh compris.
- [ ] Chaque signature passe les vecteurs officiels et la vérification du backend.
- [ ] NTLM et Negotiate passent contre le conteneur dédié.
- [ ] Aucun jeton en clair sur disque.
