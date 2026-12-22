# 34 : CLI `ufetch` et profils

**Phase** P2 · **Statut** à faire · **Dépend de** 22, 30, 31 · Les plans 52 (`mcp`), 55 (`mock`), 56 (`docs`), 57 (`schedule`), 62 (`load`), 67 (`serve`) ajoutent leur commande. Modèle : CLI de turbodl.

## But
Binaire unique `ufetch` sur `uf-core`. Chaque commande pilotable par des profils JSON/YAML dont les clés sont exactement les noms longs des options. Schéma généré, aucun secret dans les profils, documentation vérifiée par `docs_sync`. Termine aussi le plan 06 (erreurs traduites dans le CLI).

## Commandes
| Commande | Rôle |
|---|---|
| `send <requête>` | envoie une requête (id, chemin dans la collection, ou fichier `.req.yaml`/`.gql.yaml`…) et affiche la réponse |
| `run <cible>` | collection, dossier, collection Postman directement, ou `.auto.yaml` ; options proches de Newman : `-e`, `-g`, `-d`, `-n`, `--bail`, `--reporters`, `--timeout-request`, `-k`, `--export-environment`, `--delay-request`, `--update-snapshots`, `--input`, `--from-step`, `--resume`, `--output` |
| `import` / `export` / `convert` | plans 22, 35 ; `--strict`, `--with-current-values` |
| `fmt [--check]` | `uf_store::file::{format, is_formatted}` |
| `migrate` | réécrit la collection au format courant |
| `scan` | plan 38 |
| `configure <profil>` | écrit un profil validé |
| `settings list\|get\|set\|reset\|edit\|path --scope user\|collection` | plan 09 |
| `collections list\|add\|new\|clone\|remove\|fav\|unfav\|tag\|export\|import` | plan 11 ; les autres commandes acceptent un nom de collection à la place d'un chemin |
| `secrets …` | plan 15 (lot P2 `age`) |
| `completions <shell>` | bash, zsh, fish, PowerShell (`clap_complete`) |

## Profils
Clés = noms longs des options sans `--`, kebab-case ; `command:` facultatif ; argument positionnel nommé comme dans l'aide.
```yaml
# ci.profile.yaml
$schema: ./profile.schema.json
command: run
target: ./mon-api
environment: staging
iterations: 3
delay-request: 500
timeout-request: 10000
reporters: [cli, junit]
reporter-junit-export: out/junit.xml
bail: true
```
```bash
ufetch run -p ci.profile.yaml
ufetch -p ci.profile.yaml                     # commande lue dans le profil
ufetch run -p ci.profile.yaml --iterations 1  # la ligne de commande l'emporte
ufetch run -p default                         # <config>/profiles/default.profile.yaml
```
Règles :
- JSON ou YAML (sous-ensemble strict, `uf_store::yaml`), selon l'extension.
- Option répétable → liste ; drapeau → booléen ; options `k=v` (`--env-var`, `--header`) → objet.
- Priorité (fort → faible) : ligne de commande ; `UFETCH_<OPTION>` ; profils `-p` (gauche → droite) ; profil par défaut de l'utilisateur ; paramètres de l'app (plan 09) ; défauts.
- Validation stricte avant tout envoi : clé inconnue, type invalide, option d'une autre commande → fichier, ligne, suggestion (distance de Levenshtein, crate `strsim`) ; code 2.
- Aucun secret : seulement des références (`--env-var-from-env apiKey=API_KEY`, `--password-env`). Valeur qui ressemble à un secret (entropie, préfixes connus : réutiliser les règles du plan 38 si disponibles) → code 2.
- Chemins relatifs au profil ; `~` accepté.

`ufetch configure ci.profile.yaml --command run --environment staging` ; `--from default` ; `--default` (profil par défaut). Récapitulatif affiché.

## Sorties
- Humaine : couleurs et tableaux si TTY ; `NO_COLOR`, `--no-color`, `--quiet`, `--verbose`.
- Machine : `--output json|jsonl` sur stdout, logs sur stderr ; erreurs `{ code, args }` non traduites.
- Codes : 0 succès ; 1 échec d'exécution ou de tests ; 2 profil/options invalides ; 130 Ctrl+C.
- Langue : `--lang en|fr|es`, sinon paramètre `language`, sinon `Lang::system()` ; texte des erreurs via `uf_core::i18n::Localizer::error`.

## À construire
- `apps/cli/` : crate `ufetch` (binaire), `clap` derive, une fonction par commande appelant `uf-core` (aucune logique métier dans le CLI).
- `apps/cli/src/profile.rs` : lecture du profil → `Vec<OsString>` d'arguments synthétiques insérés **avant** les vrais arguments, puis un seul `try_get_matches_from` ; ou fusion par `ArgMatches::value_source` (`ValueSource::CommandLine` l'emporte). Variables `UFETCH_*` via `#[arg(env = "UFETCH_…")]`.
- Schéma `profile.schema.json` généré en parcourant `clap::Command` (options, types, valeurs possibles, `oneOf` par commande) : test `apps/cli/tests/schema.rs` avec `UF_UPDATE_GENERATED` (comme `crates/uf-model/tests/schemas.rs`) → `schemas/profile.schema.json`.
- Tests générés depuis la liste des options : pour chaque commande, options ⇔ profil JSON ⇔ profil YAML donnent la même configuration (comparer la structure de configuration résolue, sans exécuter le réseau).
- `docs_sync` (`apps/cli/tests/docs_sync.rs`) : `ufetch <commande> --help` → options longues, chacune présente dans `apps/docs/content/{en,fr,es}/docs/cli/<commande>.md`. Exemples de profils de la doc validés contre le schéma.
- `cargo xtask package` : `ufetch-cli-<version>-windows-x64.zip`, `ufetch-cli-<version>-linux-x64-musl.tar.gz` (cible `x86_64-unknown-linux-musl`, statique), `Dockerfile` (Alpine/musl et distroless) construit en local. Publication : plan 70.
- Contrôle de taille : binaire release < 30 Mo (`opt-level = "z"` ou `s` + `lto`, `strip`, `codegen-units = 1` dans un profil `release-cli` si besoin) ; mesure `cli/binary_size` au banc.

## Critères d'acceptation
- [ ] Pour chaque commande : options, profil JSON et profil YAML produisent exactement le même résultat (tests générés depuis la liste des options).
- [ ] Ordre de priorité et fusion de profils couverts par des tests.
- [ ] Clé inconnue ou secret dans un profil : code 2 et message qui pointe la ligne.
- [ ] `profile.schema.json` régénéré au build ; `cargo xtask check` échoue s'il diffère.
- [ ] `docs_sync` passe en en, fr et es.
- [ ] Binaire < 30 Mo, sans dépendance à l'exécution (musl sous Linux).

## À cocher ailleurs une fois fait
Plan 06 (erreur traduite dans le CLI), plan 15 (`secret-missing` code 1), plan 27 (`ufetch run` code 1 sur snapshot), plan 24 (structure avec `ufetch.exe`).
