# 34 : CLI `ufetch` et profils

**Phase** P2 · **Statut** fait (Windows et Linux ; images Docker et installeurs du bureau à reconstruire : voir reste) · **Dépend de** 22, 30, 31 · Les plans 52 (`mcp`), 55 (`mock`), 56 (`docs`), 57 (`schedule`), 62 (`load`), 67 (`serve`) ajoutent leur commande. Modèle : CLI de turbodl.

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
- Machine : `--output-format json|jsonl` sur stdout, logs sur stderr ; erreurs `{ code, args }` non traduites.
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
- [x] Pour chaque commande : options, profil JSON et profil YAML produisent exactement le même résultat (tests générés depuis la liste des options).
- [x] Ordre de priorité et fusion de profils couverts par des tests.
- [x] Clé inconnue ou secret dans un profil : code 2 et message qui pointe la ligne.
- [x] `profile.schema.json` régénéré au build ; `cargo xtask check` échoue s'il diffère.
- [x] `docs_sync` passe en en, fr et es.
- [ ] Binaire < 30 Mo, sans dépendance à l'exécution (musl sous Linux). Windows : 12,3 Mo ; Linux musl : 18,5 Mo, `ldd` « statically linked », suite de tests du CLI verte sur cette cible. Dépassé depuis (P5, 25/12/2026) : 41,6 Mo sous Windows, dont 8 Mo environ pour Wasmtime (plan 64) et 7 Mo de tables de déroulement de pile. `panic = "abort"` les retirerait, mais une panique dans un script, un plugin ou un outil MCP arrêterait alors tout le processus. Revoir le budget ou retirer les plugins du CLI reste à décider.

## À cocher ailleurs une fois fait
Plan 06 (erreur traduite dans le CLI), plan 15 (`secret-missing` code 1), plan 27 (`ufetch run` code 1 sur snapshot), plan 24 (structure avec `ufetch.exe`).

## Réalisé
- `apps/cli` (crate `ufetch`) : `args`, `profile`, `schema`, `session`, `ui`, `commands/*`. Toutes les commandes du tableau, sauf `scan` (plan 38).
- Tests : `profiles` et `generated` (options ⇔ JSON ⇔ YAML, schéma, `docs_sync`), `run` et `files` contre le backend de test. Snapshot différent et secret sans valeur → code 1 ; Ctrl+C → 130, puis `--resume` sans trou ni doublon (Linux).
- Cœur : connexion à `.ufetch/local.db` gardée pendant une exécution et `synchronous = NORMAL` (1 000 pages : 14,8 s → 9,5 s).
- Bancs : `cli/binary_size`, `automation/export_1m_{jsonl,csv}_rss` (+6,0 Mo et +6,2 Mo pour un million d'éléments).
- `cargo xtask package --cli` : zip Windows (5,4 Mo) et `tar.gz` Linux musl.

## Décisions et écarts
- `--output` désigne le fichier d'une automatisation (plan 33) ; la sortie machine est `--output-format human|json|jsonl`.
- Un fichier donné par `--output` est permis hors d'une collection non approuvée : c'est l'utilisateur qui l'a choisi.
- Scripts d'une collection non approuvée : échec. `--trust` les autorise pour l'exécution, `collections trust` durablement.
- Variables écrites par les scripts : en mémoire, sauf `--persist-variables`.
- Une liste d'un profil remplace celle du profil précédent. Le profil par défaut ignore les options d'une autre commande.
- `migrate` réécrit en forme canonique : il n'existe qu'un format.
- `send` : un statut ≥ 400 n'est pas un échec en soi.
- `collections remove --delete-files` refuse s'il reste du travail non poussé.
- Schéma : `anyOf` et non `oneOf` par commande.
- Negotiate est absent du binaire musl (`spnego` seulement avec glibc).
- Pas de `secrets edit` (texte clair sur le disque) ni de `--with-current-values`.

## Reste
- Images Docker : `Dockerfile` écrit, jamais construit (`cargo xtask package --docker`).
- Installeurs et copie portable du bureau : `ufetch` y est ajouté et exigé par la liste des fichiers, mais ils n'ont pas été reconstruits.
- `secrets set|delete` et les destinataires d'équipe ne sont pas essayés contre un vrai trousseau.
