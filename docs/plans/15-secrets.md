# 15 : Secrets

**Phase** P1 (trousseau) + lot P2 (`age`) · **Statut** P1 fait (Windows ; Linux et app lancée à vérifier) — lot P2 à faire · **Dépend de** 14 · **Lié à** 38

## But
Aucune valeur sensible en clair dans git. Trousseau de l'OS (P1), fichiers chiffrés `age` partagés en équipe (P2). Masquage partout.

## Stockage

| Donnée | Où | Commité |
|---|---|---|
| Secret personnel (défaut) | Trousseau de l'OS (crate `keyring` : Windows Credential Manager, Secret Service Linux ; web : coffre chiffré, plan 66), clé `ufetch/{collectionId}/{envId}/{var}` | non |
| Secret d'équipe (P2) | `environments/{env}.secrets.age`, chiffré pour les destinataires de `ufetch.yaml` | oui, chiffré |
| Jetons OAuth (plan 28) | SQLite local, chiffrés (clé dans le trousseau) | non |

Une variable `secret: true` n'a pas de `value` dans le fichier (déjà dans `uf_model::collection::Variable`).

## À construire

### P1 (`crates/uf-core/src/secrets.rs`)
- Trait `SecretStore { get(key) -> Option<String>, set(key, value), delete(key) }` ; implémentations `KeyringStore` (desktop) et `MemSecretStore` (tests). Le trait vit côté plateforme (pas dans une crate portable).
- Résolution d'une variable secrète : variable d'environnement `UFETCH_VAR_<nom>` → trousseau → (P2) `.age` déchiffré en mémoire → sinon erreur `secret-missing { name, environment }`.
- Branchement dans le `Resolver` du plan 14 : les secrets entrent comme valeurs marquées `secret` pour que le masquage sache quoi cacher.
- Masquage : `mask(text, secrets) -> String` (remplace chaque valeur secrète par `••••`) appliqué à la console, à l'historique (plan 18 : sauf si `history.saveSecretValues`), aux exports, aux journaux.
- Permissions : `.ufetch/` et bases SQLite en 0600 (Unix) ; ACL utilisateur seul (Windows, crate `windows-acl` ou API `SetNamedSecurityInfo`).
- UI : invite « valeur manquante » (saisie enregistrée dans le trousseau) ; champ secret masqué avec bouton afficher. CLI (plan 34) : erreur `secret-missing`, code de sortie 1.
- Commandes : `secret_set(collection_id, env_id, name, value)`, `secret_delete(…)`, `secret_status(…) -> bool` (jamais de commande qui renvoie la valeur en clair hors résolution).

### Lot P2 : secrets d'équipe `age`
- Crate `age`. `ufetch.yaml` : champ `recipients: [{ name, publicKey }]` (ajouter au `Manifest`).
- `environments/{env}.secrets.age` : YAML `{ <var>: valeur }` chiffré pour tous les destinataires.
- Clé privée de l'utilisateur générée une fois, conservée dans le trousseau ; clé publique affichée pour être ajoutée par un collègue.
- Ajout / retrait de destinataire = re-chiffrement de tous les fichiers `.age`. UI + CLI (`ufetch secrets recipients add|remove`, `ufetch secrets edit <env>` au plan 34).

## Tests
- Une variable secrète ne se retrouve dans aucun fichier de la collection après édition (scan de `MemStorage::snapshot`).
- Historique : valeur masquée par défaut.
- `secret-missing` quand aucune source n'a la valeur.
- P2 : fichier chiffré pour deux destinataires, lisible par chacune des deux clés, illisible par une troisième.

## Critères d'acceptation
- [x] Une variable secrète n'apparaît jamais dans un fichier de la collection, ni dans l'historique par défaut. Fichiers : testé (`save_environment` efface la valeur, scan du lint) ; historique à revérifier au plan 18.
- [x] Valeur manquante : invite dans l'UI, erreur explicite (code 1) dans le CLI. Invite testée et `secret-missing` explicite ; code de sortie CLI à vérifier au plan 34.

### Lot P2 : secrets d'équipe `age`
- [ ] Lot P2 : un environnement `.age` chiffré pour deux destinataires est lisible par chacun, illisible sans clé.

## Pièges
- Secret Service absent (Linux sans trousseau) : erreur explicite `secret-store-unavailable`, proposer `UFETCH_VAR_*`.
- Le critère CLI se vérifie au plan 34.
## Écarts (implémentation, P1)
- `SecretStore` vit dans `uf-core::secrets` avec `MemSecretStore` (tests) et `KeyringStore` (crate `keyring` 4.2 : Windows Credential Manager, Secret Service Linux). Le trousseau réel n'est pas exercé par les tests automatisés.
- Clé : `ufetch/{collectionId}/{envId}/{var}`. Les variables secrètes ne concernent que les environnements (`Folder.variables` est `KeyValue`).
- Ordre : une surcharge CI `UFETCH_VAR_<nom>` (portée local, plus forte) gagne sur le trousseau. Le format `.age` (P2) n'est pas implémenté.
- Masquage : `mask()` et valeurs masquées dans les aperçus (`••••`) ; console, historique et exports restent à brancher (plans 18 / 26 / 34).
- Permissions : les bases SQLite restent en 0600 sous Unix ; les ACL Windows « utilisateur seul » et les permissions de `.ufetch/` ne sont pas ajoutées.
- UI : saisie/masquage/affichage du secret dans l'éditeur d'environnement ; commandes `secret_set`, `secret_delete`, `secret_status` ; invite `secret-missing` qui enregistre puis relance l'envoi.
- `save_environment` retire la `value` de toute variable `secret` avant d'écrire le fichier ; le brouillon JSON peut porter une valeur, elle n'est jamais persistée.
