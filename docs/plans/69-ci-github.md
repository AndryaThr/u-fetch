# 69 : Intégration continue (GitHub Actions)

**Phase** P8 · **Statut** à faire · **Dépend de** 01 (`cargo xtask`), 05 · **Suite** 70 · Modèle : workflows de turbodl.

## But
Brancher sur GitHub Actions les contrôles locaux existants. **La CI n'invente aucun contrôle** : elle appelle les mêmes commandes `cargo xtask`.

## À construire (`.github/workflows/`)

### `test.yml` (PR et push)
Matrice `windows-latest` + `ubuntu-22.04` (glibc ancienne) :
- `cargo xtask check` (avec `--locked` pour cargo ; installer cargo-deny, cargo-audit, cible wasm32, Node 22, corepack/yarn) ;
- `cargo xtask bench` sur runners stables, comparé à la référence de la branche principale (stocker `bench/baseline/<os>.json` de `main` comme artefact ou dans une branche dédiée) ; régression > 10 % ou budget dépassé → échec ; historique publié en artefact JSON puis page du site ;
- `cargo xtask e2e` : E2E desktop (WebdriverIO + `tauri-driver`), parcours hors ligne (namespace réseau Linux ou proxy journalisant), comparatif Newman vs `ufetch run`, conteneurs NTLM/Kerberos et HTTP/3 ;
- tests de génération de code (runtimes installés : Python, Node, Go, Java, .NET, PHP, Ruby…) ;
- recettes CI du plan 57 dans un dépôt d'exemple.

### `nightly.yml`
Quotidien s'il y a eu des commits (comparer `HEAD` au dernier nightly) ou manuel : `cargo xtask fuzz <durée longue>` ; builds non signés Windows et Linux en artefacts ; appellera `package.yml` et `deploy-docs.yml` (plans 70, 71).

### Pratiques
- Caches `Swatinem/rust-cache` et yarn.
- Branche principale protégée : `test.yml` obligatoire.
- Licences : `cargo deny` refuse GPL/AGPL dans le binaire (déjà dans `deny.toml`).

## Critères d'acceptation
- [ ] Une PR qui casse clippy, un test, la compilation WASM ou un budget de performance est bloquée.
- [ ] Les commandes lancées en CI sont exactement les commandes `cargo xtask` locales.
- [ ] Le nightly produit des builds Windows et Linux téléchargeables et un rapport de fuzzing.

## Piège
Le banc est bruité (plan 05) : runners dédiés ou seuils par mesure, sinon faux échecs.
