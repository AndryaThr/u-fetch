# 09 : Paramètres

**Phase** P1 (socle) · **Statut** fait (reste : jeux de raccourcis VS Code / Postman et conflits, voir Écarts) · **Dépend de** 06, 07 · Chaque plan suivant ajoute ses paramètres ici.

## But
Paramètres en couches superposées, un fichier YAML validé par un schéma généré, écran généré depuis le schéma, provenance de chaque valeur affichée.

## Niveaux (du plus faible au plus fort)

| Niveau | Source | Contenu permis |
|---|---|---|
| `builtin` | défauts dans le binaire | tout |
| `install` | Windows `<dossier d'install>\config\settings.default.yaml` ; Linux `/etc/u-fetch/settings.yaml` | tout (proxy d'entreprise, CA…) |
| `user` | `%APPDATA%\u-fetch\settings.yaml` ; `~/.config/u-fetch/settings.yaml` (crate `dirs`) ; web : localStorage | tout |
| `collection` | `ufetch.yaml > settings` (commité) | requêtes par défaut, runner, automatisations ; **jamais l'apparence** |
| `folder` / `request` | fichiers de la collection (plan 03) | réglages de requête |
| `cli` | options et profils (plan 34) | tout ce qui s'applique à une exécution |

## À construire

### Modèle (`crates/uf-model/src/settings.rs`, portable)
- `record!` `AppSettings` avec sous-records : `General`, `Fonts` (4 zones × family/size/lineHeight/ligatures/weight), `RequestDefaults`, `EditorSettings`, `ResponseSettings`, `HistorySettings`, `GitSettings`, `SecuritySettings`, `Shortcuts` (`Vec<KeyBinding { action, keys }>`).
- `uf_model::collection::Settings` est remplacé par `CollectionSettings { requestDefaults }` : `ufetch.yaml > settings` a la même forme que `settings.yaml`, limitée à `COLLECTION_KEYS`. Corpus et schémas mis à jour.
- Tous les champs en `opt` (une couche partielle) ; les défauts vivent dans `builtin()`.

### Couches (`crates/uf-core/src/settings.rs`)
- `enum Layer { Builtin, Install, User, Collection, Folder, Request, Cli }`.
- Chaque couche = `uf_model::node::Node` partiel lu par `uf_store::yaml::parse`. Fusion profonde clé par clé (les listes remplacent, ne fusionnent pas).
- `Effective { value: AppSettings, origin: BTreeMap<String /*chemin "requestDefaults.timeoutMs"*/, Layer> }`.
- `fn resolve(layers: &[(Layer, Node)]) -> (Effective, Vec<CoreError /*settings-invalid*/>)` : valeur invalide ignorée avec avertissement `settings-invalid { path, line, value }`, jamais bloquant.
- `fn set(scope: Layer, path: &str, value: Node)` / `reset(scope, path)` : réécrit seulement le fichier de cette couche, en forme canonique.
- Rechargement à chaud : `notify` sur le fichier utilisateur (debounce 50 ms) → événement `settings_changed` par Channel.
- Couche collection refusée pour les clés d'apparence (`settings-scope-forbidden`).

### Schéma
- `schemas/settings.schema.json` généré par le test `crates/uf-model/tests/schemas.rs` (même mécanisme, `cargo xtask gen`). Le fichier utilisateur peut porter `# yaml-language-server: $schema=…`.

### IPC et UI
- Commandes : `settings_get() -> Effective`, `settings_schema() -> String`, `settings_set(scope, path, value)`, `settings_reset(scope, path?)`, `settings_import(yaml)`, `settings_export(scope) -> String`.
- `packages/ui/src/settings/SettingsView.tsx` : formulaire **généré depuis le schéma** (type → widget : booléen, enum, nombre, texte, liste), recherche, groupes par catégorie, provenance (« 30 000 ms ← collection *mon-api* ») et bouton « revenir à la valeur héritée ».
- Libellés Fluent : `setting-<chemin>` et `setting-<chemin>-help` (chemin avec `-` au lieu de `.`) dans `locales/*/settings.ftl`. Le contrôle i18n vérifie la parité ; ajouter un test qui vérifie qu'une clé existe pour chaque chemin du schéma.
- Appliquer : langue (`I18n.setLanguage`), polices et densité (variables CSS du plan 07).

## Paramètres P1

| Catégorie | Paramètres (défaut) |
|---|---|
| Général | `language` (système sinon `en`), `theme`/`colorScheme.*`/`accentColor` (plan 10), `density` (`comfortable`), `fonts.*` (plan 07), `startup` (rouvrir les dernières), `collections.defaultFolder` (`~/u-fetch/collections`), `collections.openIn` (fenêtre courante), `confirmations.*` (toutes activées) |
| Requêtes par défaut | `timeoutMs` 30000, `connectTimeoutMs` 10000, `followRedirects` true, `maxRedirects` 10, `keepMethodOnRedirect` false, `authOnRedirect` false, `verifyTls` true, `tlsMinVersion` `1.2`, `httpVersion` `auto` (`1.1`/`2`/`3`), `userAgent` `u-fetch/<version>`, `defaultHeaders` [], `encodeUrl` true, `cookieJar` true, `decompress` true, `proxy` `system`, `dnsOverrides` [], `ipPreference` `auto`, `maxResponseInMemoryMb` 1 |
| Éditeur | taille, tabulation, retour à la ligne, mode Vim, fermeture des crochets, formatage JSON au collage |
| Réponses | vue par défaut, formatage auto, seuil du visualiseur virtuel (5 Mo), scripts dans la preview HTML (false) |
| Historique | conservation, taille max, enregistrer les bodies, **enregistrer les valeurs secrètes (false)**, emplacement, vider le cache |
| Git | identité, branche par défaut, pull `merge`/`rebase`, **fetch automatique (false)** |
| Sécurité | vérifier les mises à jour (**false**), masquer les secrets (true) |
| Raccourcis | remappage, détection de conflits, jeux u-fetch / VS Code / Postman |

CLI `ufetch settings list|get|set|reset|edit|path --scope user|collection` : plan 34 (logique déjà dans le cœur).

## Tests
- Fusion et provenance sur les 6 niveaux (table de cas).
- Valeur invalide ignorée avec avertissement, les autres valeurs restent.
- Écriture d'une couche : seul son fichier change, forme canonique.
- Couche collection : clé d'apparence refusée.
- Vitest : un widget par type de schéma, bouton « valeur héritée ».

## Écarts
- `settings-invalid` porte `{ path, layer, value }` sans numéro de ligne : `Node` ne garde pas les positions.
- Listes (`defaultHeaders`, `dnsOverrides`, `shortcuts`) éditées en JSON dans un champ texte.
- Raccourcis : le remappage (`shortcuts`) est appliqué ; jeux VS Code / Postman et détection des conflits restent à faire (avec l'écran des raccourcis).
- Couches `folder` et `request` : gérées par `resolve`, alimentées quand l'envoi existera (plan 13).

## Critères d'acceptation
- [x] Langue et requêtes par défaut modifiables dans l'UI et dans le fichier, avec effet immédiat (Vitest pour l'UI, test Rust du watcher ; à revoir dans l'app lancée).
- [x] La provenance affichée est correcte sur les 6 niveaux (tests).
- [x] `settings.schema.json` est régénéré au build ; `cargo xtask check` échoue s'il diffère de la version commitée.
- [x] Tous les paramètres sont documentés dans les trois langues (test Vitest : libellé et aide pour chaque chemin du schéma).

## Révision du plan 65

- Une vingtaine de paramètres s'affichaient sans aucun effet. Ils agissent tous maintenant : éditeur (tabulation, retour à la ligne, Vim, fermeture des parenthèses, JSON collé), réponse (vue par défaut, mise en forme, scripts de l'aperçu HTML), démarrage à vide, champs secrets visibles, identité git, branche par défaut, mode de pull. Tests : `packages/ui/src/preferences.test.tsx`, `crates/uf-git/tests/preferences.rs`.
- Retirés, faute de fonction à régler : `general.confirmations.closeUnsaved` (tout s'enregistre seul), `general.confirmations.deleteCollection` (le dialogue de retrait est un choix, pas une confirmation) et `security.checkUpdates` (revient avec les mises à jour, plan 72). Un fichier qui les contient encore reste lisible.
