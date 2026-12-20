# 28 : Certificats et proxy

> Certificats client (mTLS) et CA personnalisées par hôte, proxys HTTP/HTTPS/SOCKS5 avec authentification.

**Phase :** P2 · **Dépend de :** [08](08-parametres.md), [12](12-editeur-requete-http.md)

## Périmètre
### Certificats
- **Certificats client** PEM (cert + clé) et PFX/P12 (avec mot de passe secret), associés à un hôte ou un motif d'hôte.
- **CA personnalisées** par hôte ou globales (CA interne d'entreprise), en plus du magasin système.
- Réglages `caCertificates` et `clientCertificates` (plan 08) aux niveaux installation, utilisateur et collection (chemins relatifs à la collection).
- La vérification TLS reste activée par défaut ; la désactiver pour une requête est **signalé visuellement en permanence**.

### Proxy
- `system` (proxy de l'OS, PAC), `none`, ou personnalisé : HTTP, HTTPS, SOCKS5 ; authentification ; liste d'exclusions.
- Par défaut d'installation (administrateur), par utilisateur, par requête.
- Variables d'environnement `HTTP_PROXY`, `HTTPS_PROXY`, `NO_PROXY` respectées par le CLI.

## Backend de test
HTTPS avec CA de test, `/mtls` (certificat client exigé), certificats expiré et autosigné sur des ports dédiés, proxy `CONNECT` authentifié ([04](04-backend-de-test.md)).

## Critères d'acceptation
- [ ] `/mtls` passe avec le bon certificat (PEM et PFX), échoue sans.
- [ ] Un certificat expiré est refusé par défaut, avec un message clair.
- [ ] Toutes les requêtes passent par le proxy authentifié quand il est configuré ; les hôtes exclus non.
