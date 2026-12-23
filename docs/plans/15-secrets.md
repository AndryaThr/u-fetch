# 15 : Secrets

**Phase** P1 (trousseau) + lot P2 (`age`) · **Statut** fait (Windows ; Linux et app lancée à vérifier) · **Dépend de** 14 · **Lié à** 38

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
- Ajout / retrait de destinataire = re-chiffrement de tous les fichiers `.age`. UI + CLI (`ufetch secrets recipients add|remove`, `ufetch secrets edit <env>`).

## Tests
- Une variable secrète ne se retrouve dans aucun fichier de la collection après édition (scan de `MemStorage::snapshot`).
- Historique : valeur masquée par défaut.
- `secret-missing` quand aucune source n'a la valeur.
- P2 : fichier chiffré pour deux destinataires, lisible par chacune des deux clés, illisible par une troisième.

## Critères d'acceptation
- [x] Une variable secrète n'apparaît jamais dans un fichier de la collection, ni dans l'historique par défaut. Fichiers : testé (`save_environment` efface la valeur, scan du lint) ; historique à revérifier au plan 18.
- [x] Valeur manquante : invite dans l'UI, erreur explicite (code 1) dans le CLI. Invite testée et `secret-missing` explicite ; code 1 testé dans le CLI (plan 34).

### Lot P2 : secrets d'équipe `age`
- [x] Lot P2 : un environnement `.age` chiffré pour deux destinataires est lisible par chacun, illisible sans clé. `uf-core/tests/team.rs` (X25519, deux clés, tiers refusé, re-chiffrement).
- [x] Édition : `ufetch secrets edit <env>` déchiffre la table dans un fichier temporaire privé, l'ouvre dans l'éditeur, valide les noms `secret: true` et les valeurs non vides puis re-chiffre ; le TeamPanel choisit l'environnement, saisit masqué/affiche, enregistre via `team_secret_set`, retire après confirmation et confirme l'enregistrement. Tests : `apps/cli/tests/secrets.rs`, `packages/ui/src/variables/team.test.tsx`, `packages/ui/src/i18n.test.ts` (fr/en/es).
- [x] Destinataires et re-chiffrement : ajout/retrait couverts dans `crates/uf-core/tests/team.rs` et `apps/cli/tests/secrets.rs` ; l'ajout après chiffrement rend le fichier lisible par le nouveau destinataire, le retrait le lui ferme, le dernier retrait est refusé et un fichier indéchiffrable n'entraîne aucune écriture.

## Pièges
- Secret Service absent (Linux sans trousseau) : erreur explicite `secret-store-unavailable`, proposer `UFETCH_VAR_*`.
- Le critère CLI est vérifié au plan 34 (`apps/cli/tests/run.rs`).
## Écarts (implémentation, P1)
- `SecretStore` vit dans `uf-core::secrets` avec `MemSecretStore` (tests) et `KeyringStore` (crate `keyring` 4.2 : Windows Credential Manager, Secret Service Linux). Le trousseau réel n'est pas exercé par les tests automatisés.
- Clé : `ufetch/{collectionId}/{envId}/{var}`. Les variables secrètes ne concernent que les environnements (`Folder.variables` est `KeyValue`).
- Ordre : une surcharge CI `UFETCH_VAR_<nom>` (portée local, plus forte) gagne sur le trousseau ; le fichier `.age` d'équipe est consulté après le trousseau (voir P2).
- Masquage : `mask()` et valeurs masquées dans les aperçus (`••••`) ; console, historique et exports restent à brancher (plans 18 / 26 / 34).
- Permissions : les bases SQLite restent en 0600 sous Unix ; les ACL Windows « utilisateur seul » et les permissions de `.ufetch/` ne sont pas ajoutées.
- UI : saisie/masquage/affichage du secret dans l'éditeur d'environnement ; commandes `secret_set`, `secret_delete`, `secret_status` ; invite `secret-missing` qui enregistre puis relance l'envoi.
- `save_environment` retire la `value` de toute variable `secret` avant d'écrire le fichier ; le brouillon JSON peut porter une valeur, elle n'est jamais persistée.

## Écarts (implémentation, lot P2)
- `Manifest.recipients: Vec<Recipient { name, publicKey }>` (omis quand vide) ; clé publique `age1…` X25519 classique, identité `AGE-SECRET-KEY-1…` générée à la demande et conservée au trousseau sous `ufetch/identity/x25519`.
- Surcharge d'identité : `UFETCH_AGE_IDENTITY` fournit une identité `AGE-SECRET-KEY-1…` prioritaire sur le trousseau (`KeyringStore::get`) ; utilisée par les tests CLI et la CI. Le trousseau réel n'est toujours pas exercé par les tests automatisés.
- Cryptographie dans `uf-core::team` avec le crate `age` 0.13 (fonctions x25519). Les fichiers `environments/{stem}.secrets.age` sont binaires : YAML clair `{ variable: valeur }` chiffré pour tous les destinataires du manifeste.
- Lecture d'une variable secrète : `UFETCH_VAR_<nom>` (portée locale) > trousseau personnel > fichier `.age` déchiffré en mémoire > `secret-missing`.
- Ajout/retrait d'un destinataire : `team_recipient_add` / `team_recipient_remove` ; chaque opération re-chiffre tous les `.secrets.age` (échec si un fichier n'est pas déchiffrable par l'identité locale) puis écrit `ufetch.yaml`. Ajout d'une clé déjà présente : sans effet. Le re-chiffrement déchiffre et re-chiffre d'abord tous les fichiers en mémoire avant de les écrire : une erreur de déchiffrement ne modifie donc rien. Limite : les écritures restent séquentielles, sans transaction multi-fichiers (une panne disque au milieu peut laisser des destinataires mélangés).
- `team_state` expose la clé publique, les destinataires et les fichiers chiffrés ; `team_secret_set` écrit/retire une valeur d'équipe (retire le fichier quand la table devient vide). TeamPanel édite les valeurs par environnement : seules les variables `secret: true` sont listées, la saisie est masquée avec bouton Afficher/Masquer, l'enregistrement passe par `team_secret_set` puis affiche une confirmation ; le retrait demande confirmation si un fichier d'équipe existe. Les valeurs existantes ne sont jamais relues par l'UI ; le statut « Secret enregistré » peut venir du trousseau, de l'environnement ou de l'équipe ; un enregistrement multi-valeurs fait un appel par variable, sans atomicité.
- CLI : `ufetch secrets edit <env> [-c collection]` (environnement seul argument positionnel) ouvre la table claire YAML `{ nom: valeur }` dans le même éditeur que `settings edit` (`$VISUAL`, `$EDITOR`, sinon Notepad/vi). Le fichier temporaire est supprimé au retour de l'éditeur, sans garantie en cas de crash du processus ; il est privé selon `tempfile` (0600 sous Unix), non vérifié sous Windows. Seules les variables secrètes déclarées dans l'environnement sont acceptées, une valeur vide est refusée ; retirer une entrée retire le secret, un fichier vidé ou commenté retire le `.secrets.age`. Le JSON ne rapporte que l'environnement et le nombre d'entrées, jamais les valeurs.
- Le retrait du dernier destinataire est refusé (`secret-team-no-recipient`) puisque plus personne ne pourrait chiffrer/déchiffrer.
- Le masquage/console/historique reste à brancher (plans 18/26/34) ; les critères P2 sont couverts par les tests crypto, CLI et UI automatisés. L'édition réelle dans l'app lancée, le trousseau réel et Linux ne sont pas vérifiés (tests Windows seulement).
