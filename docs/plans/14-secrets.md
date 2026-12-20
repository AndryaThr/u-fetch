# 14 : Secrets

> Les valeurs sensibles ne sont jamais dans git en clair : trousseau de l'OS pour l'usage personnel (P1), fichiers chiffrés `age` pour le partage en équipe (P2).

**Phase :** P1 (trousseau) + lot P2 (`age`) · **Dépend de :** [13](13-variables-environnements.md) · **Lié à :** [37 Scan de secrets](37-scan-secrets.md)

## Stockage
| Donnée | Où | Commité |
|---|---|---|
| Valeur secrète, usage personnel (défaut) | **Trousseau de l'OS** (Windows Credential Manager, Secret Service sous Linux ; coffre chiffré dans la version web, plan 65), clé `ufetch/{collectionId}/{env}/{var}` | Non |
| Valeur secrète partagée par l'équipe (lot P2) | `environments/{env}.secrets.age`, chiffré avec `age` pour les destinataires listés dans `ufetch.yaml` (clés publiques) | Oui (chiffré) |
| Jetons OAuth obtenus | SQLite local, chiffrés avec une clé conservée dans le trousseau | Non |

Une variable marquée `secret: true` n'a pas de valeur dans le fichier d'environnement.

## Résolution
Trousseau → fichier `.age` déchiffré en mémoire → invite « valeur manquante » dans l'UI, ou erreur explicite dans le CLI. En CI : variables d'environnement `UFETCH_VAR_<nom>`.

## Protection de l'affichage
- Secrets masqués dans l'UI, la console, l'historique et les exports (option « enregistrer les valeurs secrètes » désactivée par défaut).
- Permissions restrictives sur `.ufetch/` et les bases SQLite (0600 / ACL utilisateur).

## Lot P2 : secrets d'équipe `age`
- Gestion des destinataires (ajout, retrait, re-chiffrement) depuis l'UI et le CLI.
- Clé privée de l'utilisateur dans le trousseau. Équivalent de SOPS, sans service externe.

## Critères d'acceptation
- [ ] Une variable secrète n'apparaît jamais dans un fichier de la collection, ni dans l'historique par défaut.
- [ ] Valeur manquante : invite dans l'UI, erreur explicite (code 1) dans le CLI.
- [ ] Lot P2 : un environnement `.age` chiffré pour deux destinataires est lisible par chacun, illisible sans clé.
