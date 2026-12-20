# 02 : Spikes techniques

> Lever les risques techniques **avant** d'écrire les fonctionnalités. Chaque spike se conclut par un ADR mis à jour dans la [référence architecture](74-reference-architecture.md#6-décisions-darchitecture-adr) : « validé » ou « bascule vers l'alternative ».

**Phase :** P0 · **Dépend de :** [01](01-socle-monorepo.md)

| Spike | Critère de réussite | Repli si échec |
|---|---|---|
| **libcurl statique** (curl-sys + nghttp2 + TLS) sur Windows et Linux | GET HTTPS en HTTP/2 avec timings DNS/TCP/TLS/TTFB et callback de debug, compilé sous Windows et sous Linux par `cargo xtask check` | hyper + rustls, avec NTLM, Kerberos et SigV4 réimplémentés |
| **QuickJS** (rquickjs) | Contexte créé en < 1 ms ; chai + lodash en bytecode chargés en < 10 ms ; timeout et limite mémoire fonctionnels | Boa ; en dernier recours, V8 (deno_core) |
| **Format YAML** | Choix de la crate de parsing (`saphyr` ou `serde_yaml_ng`) ; émetteur canonique pour la requête type ; 10 000 fichiers parsés en < 500 ms (rayon, SSD) | Autre crate ; parser du sous-ensemble strict écrit à la main |
| **Gros bodies** | Prototype du visualiseur virtuel : JSON de 500 Mo défilable à 60 fps, RAM de l'UI < +100 Mo | Vue paginée côté cœur |
| **IPC** | Protocole `uf://` avec lecture par plages + Channel de streaming ; types TS générés | Commandes découpées en morceaux |
| **git** | gix (status, diff, log) + CLI `git` (push/pull avec credential helper) ; réévaluation du push dans gix | libgit2 (git2-rs) |

Les spikes propres à une phase ultérieure sont décrits dans leur plan :
- compression WebSocket : [42](42-websocket.md) ;
- bibliothèque Socket.IO : [44](44-socketio.md) ;
- module WSDL/XSD : [46](46-soap-complet.md) ;
- QuickJS en WASM : [66](66-web-socle.md).

## Critères d'acceptation
- [ ] Chaque spike a un résultat mesuré, un ADR mis à jour et du code de preuve conservé dans `bench/` ou `crates/`.
