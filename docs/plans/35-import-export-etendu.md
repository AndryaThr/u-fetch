# 35 : Import / export étendu

**Phase** P2 + lot P5 · **Statut** à faire · **Dépend de** 22, 26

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
- [ ] Allers-retours sans perte sur le corpus de chaque format exportable.
- [ ] Un export Postman v2.1 → Bruno → u-fetch conserve requêtes, auth, variables et exemples ; les scripts non traduisibles sont listés.
- [ ] Un fichier `.http` JetBrains avec scripts s'exécute dans u-fetch avec les mêmes résultats.

### Lot P5
- [ ] Import Paw / RapidAPI et RAML 1.0 sur leur corpus. *(case ajoutée pour suivre le lot P5 de l'index)*
