# 47 : gRPC

**Phase** P3 · **Statut** à faire · **Dépend de** 13, 41 (journal pour le streaming)

## But
Appels gRPC unary et les trois modes de streaming, schéma depuis `.proto` ou server reflection, messages dynamiques.

## Format `*.grpc.yaml`
```yaml
format: 1
id: 01JFT0GRPC000000000000000A
name: GetOrder
url: "{{grpcHost}}:443"            # grpc:// ou grpcs:// accepté
proto: protos/orders.proto         # absent = reflection
service: orders.v1.OrderService
method: GetOrder
metadata:
  - { name: x-tenant, value: "{{tenant}}" }
auth: { type: inherit }
settings: { deadlineMs: 5000, tls: true }
message: |
  { "id": "{{orderId}}" }
messages: []                       # streaming client : messages enregistrés
```
`record!` `GrpcRequest`, `Kind::Grpc`, corpus, schéma.

## À construire
- `crates/uf-exec/src/grpc/` : `tonic` (transport, TLS, mTLS, proxy si possible) + `prost-reflect` (messages dynamiques JSON ↔ protobuf).
- Schéma : `.proto` de `protos/` (imports résolus, compilation avec `protox` en Rust pur, sans `protoc`) ou server reflection (`tonic-reflection` client, v1 et v1alpha) ; copie hors ligne des descripteurs dans `protos/`.
- Unary ; streaming serveur, client, bidirectionnel → `Adapter` du plan 41 (journal, scripts, automatisations).
- Métadonnées, deadlines, statut gRPC et détails d'erreur (`google.rpc.Status` décodé si présent).
- Exemple de message généré depuis le descripteur ; autocomplétion des champs (UI à partir du schéma JSON dérivé).
- Étapes `grpc:` dans les automatisations ; `uf.grpc` dans les scripts ; génération de code `grpcurl` (plan 23) ; import des `.proto`.

## Backend de test (`tests/server/src/routes/grpc.js`)
Service gRPC (unary + 3 modes de streaming) avec server reflection (`@grpc/grpc-js`, `@grpc/proto-loader`, `@grpc/reflection`) ; `.proto` dans `tests/server/protos/` ; port dédié `GRPC_PORT`. Erreurs avec détails. Tests `node:test`.

## Critères d'acceptation
- [ ] Les quatre modes fonctionnent contre le backend, par `.proto` et par reflection.
- [ ] Un statut d'erreur gRPC s'affiche avec ses détails.
