# 11 : Gestionnaire de collections

**Phase** P1 · **Statut** fait (Windows ; Linux et app lancée à vérifier) · **Dépend de** 03, 07 · **Lié à** 21 (aperçu git), 22 (import)

## But
Écran d'accueil : collections connues, favoris (collections et requêtes), récents, étiquettes, création / clone / ajout / retrait. **Une collection = un dossier = un dépôt git.** Les données du gestionnaire sont locales à l'utilisateur, jamais dans un dépôt.

## À construire

### Création d'éléments (`crates/uf-model`)
- `id::new_ulid()` (crate `ulid`, feature sans `std::time` pour wasm si besoin ; sinon horloge fournie par l'appelant).
- `slug::slugify(name) -> String` (minuscules ASCII, `-`, translittération simple des accents, longueur ≤ 64, jamais vide) + gestion des collisions (`-2`, `-3`).

### Création de collection (`crates/uf-core/src/collections.rs`)
- `create(dir, name) -> CollectionRef` : écrit `ufetch.yaml` (format 1, ULID, nom), `collection/_folder.yaml`, `environments/`, `.gitignore` = `uf_store::collection::GITIGNORE`, puis `git init` et commit initial (« chore: create collection »).
- `add_existing(dir)` : vérifie `ufetch.yaml` ; signale si `.ufetch/` n'est pas ignoré (`ignores_local_state`).
- `clone(url, dir)` : HTTPS et SSH via CLI `git clone` (credential helpers et agent SSH gérés par git). Progression par Channel (`--progress`, stderr parsé), annulable.
- Collection dans un sous-dossier d'un dépôt : détecter le dépôt parent (`git rev-parse --show-toplevel`), le signaler ; les opérations git filtreront sur le dossier (plan 21).

### Git minimal (`crates/uf-git`, créée ici)
- `init(dir)`, `clone(url, dir, progress, cancel)`, `toplevel(dir)`, `has_unpushed(dir) -> bool` (pour la suppression). CLI `git` via `std::process::Command`, sortie en `C` locale (`LC_ALL=C`). Le plan 21 y ajoute gix et le reste.

### Base globale (`crates/uf-db`, premier usage)
- SQLite `rusqlite` (feature `bundled`), fichier `%LOCALAPPDATA%\u-fetch\global.db` / `~/.local/share/u-fetch/global.db` (crate `dirs`), permissions 0600 / ACL utilisateur.
- Migrations versionnées (`PRAGMA user_version`), une fonction par version.
- Tables : `collections(id, path, name, color, archived, added_at, last_opened_at)`, `collection_tags(collection_id, tag)`, `favorites(kind /*collection|request|automation*/, collection_id, item_id, position)`, `recents(kind, collection_id, item_id, opened_at)`, `globals(name, value, secret)` (variables globales, plan 14), `ui_state(key, value)` (onglets, panneaux : remplace le stockage provisoire du plan 07).
- L'aperçu git (branche, avance/retard, modifications, dernier commit, mini graphe) vient du plan 21 ; d'ici là, afficher seulement le nom de branche.

### Export / import de la liste
- YAML : `[{ path, remote, name, tags, color, favorite }]`. À l'import, une collection absente du disque et qui a un `remote` est reclonée dans `collections.defaultFolder`.

### IPC et UI
- Commandes : `collections_list`, `collection_create`, `collection_clone` (Channel de progression), `collection_add`, `collection_remove(id, delete_files: bool)`, `collection_relocate`, `collection_set(id, {color, tags, archived})`, `favorite_toggle`, `favorites_reorder`, `recents_list`, `collections_export`, `collections_import`.
- `packages/ui/src/collections/` : `CollectionsView.tsx` (liste, recherche floue via `palette_search` du plan 07, favoris triables par glisser-déposer et au clavier, `Ctrl+1…9`), dialogues création / clone / suppression (double confirmation, avertissement si commits non poussés), état « introuvable » + « relocaliser ».
- Ouverture : une collection par fenêtre ou plusieurs dans la même fenêtre (onglets de collection), selon `collections.openIn`.

## Backend de test
Aucune route HTTP. Les tests de clone utilisent un dépôt nu local (`file://` et chemin). SSH : test manuel, ou serveur SSH local en test ignoré par défaut.

## Tests
- Création : fichiers attendus, forme canonique, `git log` contient un commit.
- `git status` de la collection vide après toute action du gestionnaire.
- Export → base vide → import : clone depuis le dépôt nu.
- Migrations de `uf-db` : base vide → dernière version ; ouverture idempotente.

## Critères d'acceptation
- [x] Créer, cloner (HTTPS et SSH), ajouter et retirer une collection depuis l'écran. Parcours joué dans la vraie application, sans fenêtre visible (`apps/desktop/e2e`, plan 65) : clone et push en HTTPS sous Windows et Linux, en SSH sous Linux. L'ajout d'un dossier passe par le dialogue du système, qu'un test ne pilote pas : cœur et écran testés séparément.
- [x] Favoris de collections et de requêtes persistants, triables, accessibles au clavier (uf-db + Vitest : bascule, Alt+Haut/Bas, glisser-déposer, `Ctrl+1…9`).
- [x] Aucune donnée du gestionnaire n'apparaît dans `git status` d'une collection (test `creates_a_canonical_committed_collection`, `--ignored` compris).
- [x] Export de la liste puis import sur une machine vierge : les collections sont reclonées (test `export_then_import_on_a_blank_machine_reclones`, Windows ; Linux à vérifier).

## Écarts
- ULID sans crate : `uf_model::id::ulid(millis, random)` (portable, l'appelant fournit horloge et aléa) ; `uf_core::collections::new_id()` tire l'aléa de `RandomState` (graine du système).
- `slug::unique(base, taken)` gère les collisions ; `collections::free_dir(parent, name)` choisit le dossier.
- Sans identité git configurée, le commit initial est signé `u-fetch <u-fetch@localhost>` (sinon `git commit` échoue).
- `environments/` est créé vide : git ne le suit pas, il est absent après un clone.
- Commandes en plus : `collection_clone_cancel`, `collection_unpushed`, `collection_opened`, `favorites_list`, `ui_state_get/set`, `pick_folder` et `save_text` (`tauri-plugin-dialog`, appelé seulement côté Rust : aucune permission JS). Import de la liste par le sélecteur de fichier du webview.
- `has_unpushed` compte aussi les modifications non commitées (elles seraient perdues de la même façon).
- Une fenêtre ouverte pour une collection (`?collection=<id>`) n'enregistre pas l'état de la coque, pour ne pas écraser celui de la fenêtre principale.
- `Ctrl+1…9` ne sont pas remappables dans `shortcuts`.
- Favoris de requêtes : stockés, affichés et triables ; leur ouverture arrive avec le plan 13. L'onglet de collection affiche nom, chemin, branche et étiquettes ; l'arbre arrive au plan 12.
- Base globale illisible au démarrage : repli sur une base en mémoire (l'app démarre).

## Pièges
- `uf-git` et `uf-db` ne sont pas portables (wasm) : ne pas les ajouter à la liste wasm32.
- Ne jamais écrire dans `.ufetch/` de la collection ici : la base est globale.
