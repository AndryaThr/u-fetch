# u-fetch

Client API desktop **libre, gratuit et local**. Les collections sont des fichiers texte versionnés dans git ; aucun compte, aucune télémétrie.

> Projet en cours de construction. Les plans sont dans [docs/plans](docs/plans/00-index.md).

## Démarrer

Prérequis : Rust stable, Node ≥ 22 avec Corepack (`corepack enable`), et les [prérequis Tauri 2](https://v2.tauri.app/start/prerequisites/) de votre OS. Détails dans [CONTRIBUTING.md](CONTRIBUTING.md).

```sh
yarn install
yarn tauri dev        # lance l'application
cargo xtask check     # toutes les vérifications, à passer avant chaque commit
```

## Organisation

| Dossier         | Contenu                                                                                      |
| --------------- | -------------------------------------------------------------------------------------------- |
| `crates/`       | Cœur Rust (`uf-core` et ses crates)                                                          |
| `packages/ui/`  | Interface React, partagée par le bureau, le web et le site                                   |
| `apps/web/`     | Version web, publiée sous `/app/` du site                                                    |
| `apps/docs/`    | Site : accueil, documentation, téléchargements (`yarn site:build`)                           |
| `apps/desktop/` | Application Tauri 2                                                                          |
| `apps/api/`     | Serveur du site : feedback, mesure, administration (`yarn site:dev`)                         |
| `deploy/`       | Mise en ligne : serveur, workflows, retour en arrière ([deploy/README.md](deploy/README.md)) |
| `xtask/`        | Commandes `cargo xtask`                                                                      |
| `docs/plans/`   | Plans du projet                                                                              |

## Licence

Au choix, [MIT](LICENSE-MIT) ou [Apache-2.0](LICENSE-APACHE).
