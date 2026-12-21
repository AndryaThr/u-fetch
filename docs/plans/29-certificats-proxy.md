# 29 : Certificats et proxy

**Phase** P2 · **Statut** partiel (moteur, réglages, backend et tests proxy/erreurs ; mTLS à revalider sous Schannel) · **Dépend de** 09, 13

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
- libcurl : `ssl_cert`/`ssl_key` (PEM), `ssl_cert_type("P12")` (PFX) ; CA : `cainfo` ou `ssl_cainfo_blob` + magasin système (Schannel : `CURLSSLOPT_NATIVE_CA` ; Linux : bundle système). Vérifier ce que supporte le TLS choisi (Schannel sous Windows, OpenSSL vendu sous Linux).
- Erreurs TLS explicites : `tls-expired`, `tls-self-signed`, `tls-hostname`, `tls-unknown-ca`, `tls-client-cert` (clés Fluent).
- Proxy : `system` = réglages OS (Windows : WinHTTP/IE + PAC, crate `windows`/`proxy_cfg` ; Linux : variables `*_PROXY` et GNOME/KDE si disponibles) ; `custom` = `proxy`, `proxy_type`, `proxy_username/password`, `noproxy`. Le CLI respecte `HTTP_PROXY`, `HTTPS_PROXY`, `NO_PROXY`.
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
- [ ] `/mtls` passe avec le bon certificat (PEM et PFX), échoue sans. Moteur, conversion PEM→PKCS#12 Windows et fixtures prêts ; test positif ignoré sous Windows : Schannel renvoie SEC_E_INTERNAL_ERROR dans cet environnement.
- [x] Un certificat expiré est refusé par défaut, avec un message clair. Code `tls-expired` ; autosigné `tls-self-signed`.
- [x] Toutes les requêtes passent par le proxy authentifié quand il est configuré ; les hôtes exclus non. Testé avec journal `/__admin/proxy-log`.
