# 46 : gRPC

> Appels gRPC unary et les trois modes de streaming, depuis des fichiers `.proto` ou par server reflection.

**Phase :** P3 · **Dépend de :** [12](12-editeur-requete-http.md), [40](40-moteur-temps-reel.md) (journal pour le streaming)

## Périmètre
- Fichier `*.grpc.yaml` : cible, service, méthode, métadonnées, message (JSON), TLS, auth.
- **Unary** et streaming **serveur, client, bidirectionnel** ; le streaming utilise le journal du plan 40.
- Schéma depuis des fichiers `.proto` (`protos/` de la collection, imports résolus) ou **server reflection** ; copie hors ligne possible.
- Messages dynamiques (`tonic` + `prost-reflect`) ; **exemple de message généré** depuis le schéma ; autocomplétion des champs.
- Métadonnées, deadlines, statut et détails d'erreur gRPC.
- Étapes `grpc:` dans les automatisations ; tests et scripts (`uf.grpc`).
- Import des `.proto` ; génération de code `grpcurl`.

## Backend de test
Service gRPC (unary + 3 modes de streaming) avec server reflection ; `.proto` dans `tests/server/protos/` ([04](04-backend-de-test.md)).

## Critères d'acceptation
- [ ] Les quatre modes fonctionnent contre le backend, par `.proto` et par reflection.
- [ ] Un statut d'erreur gRPC s'affiche avec ses détails.
