# 02 : Spikes techniques

**Phase** P0 · **Statut** fait · **Dépend de** 01

## But
Lever les risques techniques avant les fonctions. Résultats dans les ADR du plan 74.

## Résultats et code de preuve

| Spike | Résultat | Code à réutiliser |
|---|---|---|
| libcurl statique | libcurl 8.22 (curl 0.4, features `static-curl static-ssl http2 ntlm`), Schannel, nghttp2 1.68. HTTPS HTTP/2, timings, callback de debug : OK sous Windows. NTLM absent (plan 28). Linux non vérifié. p50 libcurl 216–280 µs vs curl CLI 235–306 µs. | `bench/src/spikes/http.rs`, `bench/tests/spike_http.rs` |
| QuickJS | rquickjs 0.15. Contexte neuf 76 µs ; chai 4 + lodash 4 depuis bytecode 3,0 ms ; timeout (handler d'interruption) et limite mémoire OK. `Module::load` du bytecode est `unsafe`. | `bench/src/spikes/js.rs`, `bench/tests/spike_js.rs`, banc `js/*` |
| YAML | `saphyr-parser` 0.4 (événements), émetteur maison. Parse 15 µs, émission 7 µs, 10 000 fichiers 227–275 ms. | `crates/uf-store` |
| Gros bodies + IPC | Index de lignes creux, `uf://` par fenêtres de 256 lignes, visualiseur virtuel. 507 Mo : index 200–330 ms, 100 fps, `uf://` p50 2,3 ms, Channel ≈ 48 000 msg/s. Webview +110–150 Mo (budget +100, plan 17). | `crates/uf-core/src/body.rs`, `apps/desktop/src-tauri/src/spike.rs`, `apps/desktop/src/spike.ts`, `spike.html` |
| git | gix 0.91 : log 50 commits 6–18 ms sur 100 000 commits, parcours 376–467 ms, status, diff d'arbres (filtrer `is_tree`). Pas de push dans gix : CLI `git`. | `bench/src/spikes/git.rs`, `bench/tests/spike_git.rs`, banc `git/*` |

Spikes renvoyés aux plans concernés : compression WebSocket (42), Socket.IO (44), WSDL/XSD (46), QuickJS en WASM (66).

## Critères d'acceptation
- [x] Chaque spike a un résultat mesuré, un ADR mis à jour et du code de preuve conservé dans `bench/` ou `crates/`.
