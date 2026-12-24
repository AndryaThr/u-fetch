# 64 : Plugins WASM

**Phase** P5 · **Statut** fait, SDK pas encore publié sur crates.io · **Dépend de** 16, 22, 23, 28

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
- [ ] Un plugin d'exemple de chaque type est publié et testé. *(testés : `crates/uf-plugin/tests/examples.rs`, `crates/uf-core/tests/plugins.rs`, `apps/cli/tests/plugins.rs`. Reste la publication, un geste vers l'extérieur laissé au mainteneur : pousser le dépôt et `cargo publish -p uf-plugin-sdk`)*
- [x] Un plugin qui demande une permission non accordée est refusé. *(`a_permission_that_is_not_granted_refuses_the_installation` ; accès non déclaré : `only_granted_accesses_work`)*

## Réalisé
- `wit/ufetch-plugin.wit` : cinq mondes, plus une interface `http`. `crates/uf-plugin` : manifeste, installation dans `<config>/plugins/<id>/`, hôte Wasmtime (instance neuve, carburant, mémoire et durée bornés).
- `uf-core::plugins` : registre, compilation au premier appel, activation globale ou par `ufetch.yaml > plugins`. Branché sur l'auth (`type: plugin`), l'import (format inconnu d'u-fetch), l'export et la génération de code (`plugin:<id>`), et les gabarits (`{{fn:nom argument $variable}}`, `uf-vars::functions`).
- `uf-convert::plain` : requêtes simples échangées avec les importeurs et exportateurs, dossiers compris ; ce qu'un exportateur ne reçoit pas va dans le rapport.
- Écran `packages/ui/src/plugins/`, `ufetch plugins`, outil MCP de génération de code. Guide `apps/docs/content/*/docs/plugins.md`.
- SDK `crates/uf-plugin-sdk` et son modèle `cargo generate` (`template/`), compilé par un test pour chaque type. Exemples dans `examples/plugins/`.

## Décisions et écarts
- WASI est lié mais vide : sans lui, la bibliothèque standard de Rust ne démarre pas. Fichiers et variables d'environnement apparaissent selon les permissions ; les sockets sont toujours refusées.
- Le réseau passe par `http.send`, donc par le client d'u-fetch, vers les hôtes accordés et sans suivre de redirection. Le proxy et les certificats des paramètres ne s'y appliquent pas.
- Un plugin d'auth qui change l'hôte, le port ou le schéma de la requête doit avoir l'accès réseau correspondant : sinon il enverrait les secrets ailleurs sans permission.
- Un secret passé à une fonction rend le résultat secret ; un générateur ne reçoit que des valeurs masquées.
- Installer n'active rien. Une collection peut activer un plugin déjà installé, jamais l'installer.
- Les importeurs actifs partout seulement : un import ne se fait pas dans une collection.
