# 68 : Intégration continue (GitHub Actions)

> Brancher sur GitHub Actions les contrôles qui tournent déjà en local (`cargo xtask`), pour que chaque PR soit vérifiée sur Windows et Linux. Les workflows reprennent l'organisation de turbodl.

**Phase :** P8 · **Dépend de :** [01](01-socle-monorepo.md) (`cargo xtask`), [05](05-banc-performance.md) · **Suite :** [69 Release et publication](69-release-publication.md)

## Principe
La CI **n'invente aucun contrôle** : elle appelle les commandes `cargo xtask` utilisées en local depuis P0. Une PR verte en local est verte en CI, à l'environnement près.

## Périmètre

### `test.yml` (PR et push)
Matrice `windows-latest` + `ubuntu-22.04` (glibc assez ancienne pour couvrir les distributions supportées) :
- `cargo xtask check` (format, clippy `-D warnings --locked`, tests Rust et UI, compilation WASM des crates portables, `cargo-deny`, `cargo-audit`, audit npm, tests du backend de test, clés de traduction, schémas générés, `docs_sync` du CLI, build du site) ;
- `cargo xtask bench` sur des runners stables, comparé à la branche principale ; **régression de plus de 10 % ou dépassement de budget : merge bloqué** ; historique des mesures publié (artefact JSON, puis page du site) ;
- `cargo xtask e2e` : E2E desktop, parcours hors ligne dans un espace réseau isolé (namespace Linux, proxy qui journalise tout), comparatif Newman vs `ufetch run`, conteneurs NTLM/Kerberos et HTTP/3 ;
- tests de génération de code pour tous les langages (runtimes installés sur les runners) ;
- contrôle des recettes CI du plan 56 dans un dépôt d'exemple.

### `nightly.yml`
- Planifié tous les jours s'il y a eu des commits, ou lancé à la main.
- `cargo xtask fuzz` (campagne longue de tous les parseurs).
- Builds **non signés** Windows et Linux en artefacts ; il appellera `package.yml` et `deploy-docs.yml` (plans 69 et 70).

### Pratiques
- Caches `Swatinem/rust-cache` et yarn.
- Branche principale protégée : CI verte obligatoire.
- Licences des dépendances vérifiées : licences permissives uniquement dans le binaire (voir [référence qualité](74-reference-qualite-performance-securite.md#6-licence-et-gouvernance)).

## Critères d'acceptation
- [ ] Une PR qui casse clippy, un test, la compilation WASM ou un budget de performance est bloquée.
- [ ] Les commandes lancées en CI sont exactement les commandes `cargo xtask` locales.
- [ ] Le nightly produit des builds Windows et Linux téléchargeables et un rapport de fuzzing.
