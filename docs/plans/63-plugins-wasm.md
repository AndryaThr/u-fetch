# 63 : Plugins WASM

> Ajouter des types d'auth, des importeurs/exportateurs, des générateurs de code et des fonctions de template par des plugins sandboxés. L'API est **extraite** des traits internes existants, pas imaginée à l'avance.

**Phase :** P5 · **Dépend de :** [15](15-auth-base.md), [21](21-import-export-socle.md), [22](22-generation-code.md), [27](27-auth-avancee.md)

## Périmètre
- Traits exposés : `AuthScheme`, `Importer` / `Exporter`, `CodeGen`, fonctions de template, une fois stabilisés par 3 ou 4 implémentations internes réelles.
- Sandbox **wasmtime** ; permissions **déclarées** dans le manifeste et accordées par l'utilisateur ; **aucun accès réseau ni fichiers par défaut**.
- Installation depuis un fichier ou un dossier local (pas de registre en ligne obligatoire) ; activation par collection ou globale.
- SDK Rust et modèle de projet ; un plugin d'exemple par type.

## Critères d'acceptation
- [ ] Un plugin d'exemple de chaque type est publié et testé.
- [ ] Un plugin qui demande une permission non accordée est refusé.
