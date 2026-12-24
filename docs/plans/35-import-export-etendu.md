# 35 : Import / export étendu

**Phase** P2 + lot P5 · **Statut** fait (lot P5 compris ; Linux à vérifier) · **Dépend de** 22, 26

## But
Autres formats des outils du même genre sur le pipeline du plan 22 (traits `Importer`/`Exporter`, rapport, `ext`, corpus), et conversion des scripts entre dialectes par AST.

## Formats (un module par format dans `crates/uf-convert/src/`)

| Format | Import | Export | Notes |
|---|:-:|:-:|---|
| Postman Collection v1 | ✅ | — | ancien format |
| Postman dump de compte (zip) | ✅ | — | plusieurs collections → plusieurs collections u-fetch (un dépôt chacune) ; dézippage côté `uf-core` (crate `zip`), contenu passé dans `Input.files` |
| Insomnia v5 (YAML) | ✅ | ✅ | |
| Bruno YAML (OpenCollection) | ✅ | ✅ | selon l'état du format au moment de l'implémentation |
| Hoppscotch | ✅ | ✅ | `<<var>>` (anciennes versions) → `{{var}}` |
| Thunder Client | ✅ | — | |
| HTTPie | ✅ | ✅ | |
| `.http` / `.rest` + `http-client.env.json` | ✅ | ✅ | séparateurs `###`, `{{$uuid}}`, `{{$randomInt min max}}`, méthode `GRAPHQL` ; `> {% %}` → post-response, dialecte `jetbrains` |
| Lot P5 : Paw / RapidAPI, RAML 1.0 | ✅ | — | faible priorité |

Formats livrés par leur plan de protocole : AsyncAPI et temps réel (41–44), Altair et SDL en export (45), WSDL et SoapUI (46), `.proto` (47), Yaak (41), OpenAPI en export (53), k6 (62).

## Conversion des scripts
- `crates/uf-convert/src/scripts/` : transformation d'AST avec `oxc` (parser + codegen). Table de correspondances `pm` ↔ `bru` ↔ `insomnia` ↔ `jetbrains` (`pm.environment.set` → `bru.setEnvVar`, `pm.response.json()` → `res.getBody()`…). Appels non traduisibles laissés intacts + note au rapport.
- Appliquée à l'export vers Bruno ou `.http` ; conversion explicite dans l'UI (« convertir ce script en `pm` »), jamais implicite. Commande `script_convert(code, from, to) -> { code, notes }`.
- Automatisations exportées vers Postman/Bruno : dossier ordonné + scripts générés (plan 31).

## Tests
- Corpus `tests/corpus/<format>/` par format, allers-retours sans perte pour les formats exportables.
- Chaîne Postman v2.1 → Bruno → u-fetch : requêtes, auth, variables, exemples conservés ; scripts non traduisibles listés.
- `.http` JetBrains avec scripts exécuté contre le backend de test : mêmes résultats.
- Fuzzing des nouveaux parsers (`.http`, Hoppscotch) dans `cargo xtask fuzz`.

## Critères d'acceptation
- [x] Allers-retours sans perte sur le corpus de chaque format exportable.
- [x] Un export Postman v2.1 → Bruno → u-fetch conserve requêtes, auth, variables et exemples ; les scripts non traduisibles sont listés.
- [x] Un fichier `.http` JetBrains avec scripts s'exécute dans u-fetch avec les mêmes résultats.

### Lot P5
- [x] Import Paw / RapidAPI et RAML 1.0 sur leur corpus. *(case ajoutée pour suivre le lot P5 de l'index)*

**Réalisé.** `uf-convert/src/paw.rs` (groupes, environnements, valeurs dynamiques, auth, bodies, exemples) et `raml.rs` (traits, `resourceTypes`, types, `securitySchemes`, exemples), tests `paw_raml.rs`.

**Décisions et écarts.** Paw : export JSON seulement, son format n'est pas normalisé et le corpus est écrit à la main, sans fichier produit par l'application ; le document binaire `.paw` n'est pas lu. RAML : `uses` et `!include` ne sont pas suivis, chacun est signalé dans le rapport.

## Réalisé
- `crates/uf-convert/src/` : `postman_v1` (v1 et export de compte), `insomnia_v5`, `opencollection`, `hoppscotch`, `thunder`, `httpie`, `http_file`, `scripts`, et `common` pour ce qu'ils partagent. `import_all` rend plusieurs collections, `EXPORTS` liste les formats écrits, `export` rend les fichiers et le rapport des pertes.
- Ce qu'un format porte en plus revient à son export (`ext.<format>`) ; ce que la cible ne sait pas dire est noté (`convert-lost-*`), jamais perdu en silence.
- `crates/uf-core/src/import.rs` : archive ouverte en mémoire (20 000 fichiers et 256 Mo au plus), dossier Bruno, `write_export` (ne remplace que le fichier choisi). `automation_export.rs` : un dossier par automatisation, avec extraits, `with`, `if`, `expect` et pagination.
- UI : dialogue d'export (format, puis ce qui n'est pas gardé), bouton « Convertir en pm » de l'onglet Scripts. CLI : `--format` de `export` et `convert`, export de compte dans `import`.
- Tests : `corpus` et `fuzz` de `uf-convert` ; `.http` JetBrains exécuté puis converti en Postman, mêmes requêtes et mêmes tests (`apps/cli/tests/run.rs`) ; parité avec Newman 6.2.3 (`cargo xtask e2e --newman`). Fuzzing : 963 000 entrées sans panique.

## Trouvé en comparant avec Newman
- À l'export, un paramètre écrit dans l'URL disparaissait quand d'autres étaient dans la liste. Corrigé pour tous les formats.
- À l'import Postman, la liste `query` fait foi : un paramètre désactivé mais présent dans `raw` partait quand même.
- Une requête SOAP perdait l'auth de son dossier (le modèle SOAP n'en a pas). Elle reste une requête HTTP dès qu'une auth, un script ou un exemple s'y applique.
- `ufetch run fichier.json` envoie les fichiers placés à côté de la collection.

## Décisions et écarts
- Scripts : `oxc` lit l'arbre, puis seuls les appels reconnus sont remplacés dans le texte ; pas d'`oxc_codegen`, qui aurait perdu commentaires et mise en forme.
- `{{$randomInt min max}}` exclut la borne haute, comme REST Client et JetBrains.
- Un fichier de body hors du dossier de la collection est refusé, là où Newman le lit.
- Étapes exportées sans `reauth`, `retry`, `rateLimit`, boucle ni sortie : pas d'équivalent, c'est noté. Un délai devient `--delay-request`.
- Insomnia v5 : identifiants et dates internes des environnements non gardés. Éléments temps réel : plan 41.
- Bruno n'a ni Hawk ni JWT : c'est noté. Il n'a pas d'auth « none » de dossier : elle est posée sur chaque requête.
