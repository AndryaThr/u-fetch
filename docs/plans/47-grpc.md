# 47 : gRPC

**Phase** P3 · **Statut** fait (Windows ; Linux à vérifier) · **Dépend de** 13, 41 (journal pour le streaming)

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
- [x] Les quatre modes fonctionnent contre le backend, par `.proto` et par reflection. *(`crates/uf-exec/tests/grpc.rs`, reflection v1 et v1alpha)*
- [x] Un statut d'erreur gRPC s'affiche avec ses détails. *(détails décodés contre le backend ; affichage vérifié dans jsdom)*

## Réalisé
- `crates/uf-proto` (portable) : compilation des `.proto` sans `protoc`, imports résolus dans la collection, messages dynamiques JSON ↔ protobuf, exemple et schéma JSON d'une méthode, statut et détails (`google.rpc.*`), lecture de la server reflection.
- `crates/uf-exec/src/realtime/grpc.rs` : les quatre modes, TLS, proxy, délai, taille maximale, métadonnées et trailers. Tout appel, unaire compris, est une session du plan 41 : journal, scripts, archive et rejeu.
- Un statut autre que `OK` n'est pas un échec de session : ce sont les tests qui décident, comme pour un 404.
- Reflection : jamais sans action de l'utilisateur dans l'éditeur ; le schéma s'enregistre dans `protos/*.protoset`. Sans `proto`, l'appel lui-même interroge le serveur.
- Automatisations : étapes `grpc:`, action `end`. Scripts : `uf.grpc` (`message`, `send`, `end`, `cancel`, `status()`).
- Import des `.proto` (un dossier par service) et code `grpcurl`, exécuté contre le backend pour l'unaire et les deux flux simples.
- UI : `packages/ui/src/grpc/` (schéma, service et méthode, exemple, messages d'un flux, statut) ; complétion des clés et des valeurs par `editor/jsonSchema.ts`.

## Décisions et écarts
- `h2` et un découpage de trames maison au lieu de `tonic` : tonic attend des types connus à la compilation, et aurait doublé la connexion, le TLS et le proxy du plan 41 (ADR 12).
- `@grpc/reflection` (Node) omet les imports de ses descripteurs : ils sont déduits des types utilisés. `grpcurl` refuse ces mêmes descripteurs, donc sa commande par reflection n'a pas pu être exécutée contre le backend.
- mTLS et messages compressés : non testés contre le backend.
- UI vérifiée dans jsdom, pas encore dans l'application lancée.
