# 05 : Banc de performance

**Phase** P0 · **Statut** fait (Linux à vérifier) · **Dépend de** 01, 04

## But
Mesurer en local dès le premier jour ; une régression > 20 % ou un budget dépassé fait échouer `cargo xtask bench`. Chaque plan qui a un budget ajoute sa mesure dans le même commit.

## Ce qui existe
- `bench/` (crate `uf-bench`, `[lib] bench = false`, `[[bin]] measure` avec `bench = false`).
  - Benches criterion (`harness = false`) : `benches/store.rs` (`store/parse_request`, `emit_request`, `load_1000`, `load_10000`), `js.rs` (`js/context`, `js/context_with_chai_lodash`), `git.rs` (`git/log_first_screen`, `git/walk_100k`), `body.rs` (`body/index_500mb`, `body/read_window`).
  - `src/data.rs` : générateurs déterministes dans `target/bench-data` : `collection(n)`, `sample_request()`, `git_repo(commits)`, `large_json(mb)`.
  - `src/bin/measure.rs` : `measure http [n]` (libcurl vs curl CLI, p50), `measure startup <binaire> [runs]` (lance avec `UF_BENCH=1`, attend `UF_UI_READY` sur stdout, somme les RSS de l'arbre). Sortie : une ligne JSON par mesure `{name, value, unit}`.
  - `budgets.json` : `{ "<mesure>": { "value": n, "unit": "ns" } }`.
  - `baseline/windows.json` : référence (écrite par `--save-baseline`, fusionnée avec l'existante).
- `xtask/src/bench.rs` : lance `cargo bench -p uf-bench --benches -- [filtre] --warm-up-time 1 --measurement-time 3`, lit `target/criterion/**/new/estimates.json`, lance `measure http 10000`, build release de l'app (`yarn workspace @u-fetch/desktop build`, `cargo build --release -p uf-desktop --features custom-protocol`) puis `measure startup`. Compare : `MAX_REGRESSION = 0.10` et budgets. Tableau, `bench/history/<horodatage>.json` + `report.html` (ignorés par git).
- Options : `--only <filtre>`, `--save-baseline`.

## Ajouter une mesure
- Banc criterion : fichier `bench/benches/<domaine>.rs` + `[[bench]] name harness = false` dans `bench/Cargo.toml` ; nom `<domaine>/<mesure>`. Les crates utilisées seulement par les benches vont en `[dev-dependencies]`.
- Mesure de bout en bout : sous-commande de `measure.rs` qui émet des lignes JSON, appelée depuis `xtask/src/bench.rs`.
- Budget : entrée dans `bench/budgets.json` (unité `ns` pour les durées, octets pour la mémoire selon ce que la mesure émet).
- Puis `cargo xtask bench --only <domaine> --save-baseline`.

## Pièges
- Mesures bruitées (x2 observé sur `js/context` pendant un banc complet) : enregistrer la référence sur une machine calme, et seulement la mesure concernée (`--only`).
- RSS `startup/rss_idle` : 368 Mo, compte les pages partagées des processus WebView2 ; affiner (mémoire privée) avant de juger le budget de 250 Mo.

## Critères d'acceptation
- [x] `cargo xtask bench` tourne sous Windows et sous Linux et compare à la référence. *(Windows vérifié ; Linux à vérifier.)*
- [x] Une régression artificielle de 15 % fait échouer la commande.
- [x] Les mesures des spikes (plan 02) sont les premières entrées de la référence.

## Révision du plan 65

`startup/rss_idle` est remplacée par `startup/memory_idle` : mémoire privée de l'arbre de processus, sur une copie portable à 1 000 requêtes et 5 onglets. Résultat : 123 Mo pour 150. `cargo xtask bench --only ui` mesure la fluidité dans la vraie application.
