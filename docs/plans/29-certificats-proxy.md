# 29 : Certificats et proxy

**Phase** P2 · **Statut** fait (voir Écarts) · **Dépend de** 09, 13

## But
Certificats client (mTLS) et CA personnalisées par hôte ; proxys HTTP/HTTPS/SOCKS5 avec authentification et exclusions.

## À construire

### Paramètres (plan 09, niveaux install, user, collection)
```yaml
caCertificates:                 # en plus du magasin système
  - path: certs/ca-interne.pem  # relatif à la collection au niveau collection
    hosts: ["*.corp.example"]   # vide = global
clientCertificates:
  - hosts: ["api.example.com"]
    cert: certs/client.pem
    key: certs/client.key       # PEM
  - hosts: ["*.bank.example"]
    pfx: certs/client.p12
    passphraseSecret: clientCertPass   # nom d'une variable secrète (plan 15)
proxy:
  mode: system                  # system | none | custom
  url: http://proxy:3128        # http, https, socks5, socks5h
  auth: { username: …, passwordSecret: … }
  exclude: ["localhost", "127.0.0.1", "*.internal"]
```

### Moteur (`crates/uf-exec/src/http.rs`)
- Sélection du certificat client et des CA par motif d'hôte (glob simple `*.domaine`).
- Linux : libcurl lit PEM et PKCS#12 (OpenSSL). Windows : Schannel refuse la clé éphémère que libcurl importe, donc `identity.rs` importe l'identité (PEM converti en mémoire) dans un magasin `u-fetch-<pid>-…` de l'utilisateur, supprimé avec sa clé à la fin de l'envoi.
- CA : celles du système et celles des réglages réunies (`trust.rs`), car libcurl remplace les unes par les autres.
- Erreurs TLS explicites : `tls-expired`, `tls-self-signed`, `tls-hostname`, `tls-unknown-ca`, `tls-client-cert`, `tls-client-cert-invalid`, `tls-client-key-legacy`, `tls-ca-file`, `network-secret-missing` (clés Fluent).
- Proxy (`proxy.rs`) : `system` = variables `*_PROXY`, sinon réglages de Windows (proxy fixe ou script PAC, par WinHTTP) ; `custom` = URL, identifiants, exclusions. Un proxy écrit dans la requête (`requestDefaults.proxy`) l'emporte.
- Vérification TLS désactivée sur une requête : indicateur permanent dans l'éditeur et la réponse.

## Backend de test
- HTTPS avec CA de test (existe : `start_https()`, `ca_cert()`).
- `/mtls` sur un port TLS dédié qui exige un certificat client signé par la CA de test (générer `certs/client.{crt,key,p12}` dans `certs/gen.sh`).
- Ports dédiés avec certificat **expiré** et **autosigné** (variables `EXPIRED_PORT`, `SELFSIGNED_PORT` ; URLs affichées par l'index).
- Proxy `CONNECT` authentifié (`PROXY_PORT`, identifiants `proxy`/`proxy`) qui journalise les hôtes traversés (`/__admin/proxy-log`).

## Tests
- `/mtls` : PEM et PFX → 200 ; sans certificat → erreur TLS.
- Certificat expiré → `tls-expired` ; autosigné → `tls-self-signed`.
- Proxy : toutes les requêtes passent par lui (journal) ; hôtes exclus non.

## Critères d'acceptation
- [x] `/mtls` passe avec le bon certificat (PEM et PFX), échoue sans. Clés PKCS#8, PKCS#8 chiffrée, PKCS#1 et courbe elliptique testées ; aucun magasin ne reste dans Windows.
- [x] Un certificat expiré est refusé par défaut, avec un message clair. Code `tls-expired` ; autosigné `tls-self-signed`.
- [x] Toutes les requêtes passent par le proxy authentifié quand il est configuré ; les hôtes exclus non. Testé avec journal `/__admin/proxy-log`.
- [x] Les mots de passe se lisent par leur nom de secret, et `pm.sendRequest` suit le proxy et les certificats de la requête.
- [x] Une requête qui ne vérifie pas TLS le signale en permanence, dans l'éditeur et dans la réponse.

## Écarts
- Proxy `system` : la détection automatique (WPAD) de Windows n'est pas suivie ; GNOME et KDE non plus, sous Linux seules les variables `*_PROXY` comptent. Une exclusion `*.x` couvre aussi `x`.
- Si l'app est tuée pendant un envoi avec certificat client, le magasin `u-fetch-<pid>-…` et sa clé, chiffrée par Windows, restent dans le profil de l'utilisateur.
- Sans certificat client en TLS 1.3, le serveur coupe la connexion après la poignée de main sans dire pourquoi : l'erreur reste `http-failed`.
- Le rejeu « identique » de l'historique ne reprend ni le certificat client ni le proxy de la collection.
- Une ancienne clé PEM chiffrée (`Proc-Type: 4,ENCRYPTED`) est refusée sous Windows, avec la commande de conversion.
