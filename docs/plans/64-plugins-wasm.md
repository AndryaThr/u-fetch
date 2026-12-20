# 64 : Plugins WASM

**Phase** P5 · **Statut** à faire · **Dépend de** 16, 22, 23, 28

## But
Types d'auth, importeurs/exportateurs, générateurs de code et fonctions de template ajoutés par des plugins sandboxés. API **extraite** des traits internes stabilisés (`AuthScheme`, `Importer`/`Exporter`, `CodeGen`, fonctions de template), pas inventée.

## À construire
- Interface : WebAssembly Component Model (WIT) : `wit/ufetch-plugin.wit` avec un monde par type (`auth`, `importer`, `exporter`, `codegen`, `template-fn`) ; types calqués sur ceux des traits internes.
- Hôte : `wasmtime` (component model), limites de mémoire et de carburant (fuel) par appel ; **aucun accès réseau ni fichiers par défaut** (WASI non lié sauf permission).
- Manifeste `plugin.yaml` : `id`, `name`, `version`, `kind`, `permissions: [network:<hôtes>, files:<chemins>, env:<noms>]` ; l'utilisateur accorde les permissions à l'installation ; permission non accordée → plugin refusé (`plugin-permission-denied`).
- Installation depuis un fichier ou un dossier local (pas de registre obligatoire), dans `<config>/plugins/` ; activation globale ou par collection (`ufetch.yaml > plugins`).
- Les plugins s'enregistrent dans les mêmes registres que les implémentations internes (auth, convert, codegen, template).
- SDK Rust (`crates/uf-plugin-sdk`, publié) + modèle de projet (`cargo generate`) ; un plugin d'exemple par type dans `examples/plugins/`.

## Tests
- Chaque plugin d'exemple compilé (`wasm32-wasip2`) et exercé par un test d'intégration.
- Plugin qui demande une permission non accordée : refusé ; plugin qui tente un accès non déclaré : échec à l'appel.

## Critères d'acceptation
- [ ] Un plugin d'exemple de chaque type est publié et testé.
- [ ] Un plugin qui demande une permission non accordée est refusé.
