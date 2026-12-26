---
summary: Choisissez le fichier de votre système sur la page des téléchargements, vérifiez-le, puis installez-le. La version portable ne demande pas d’installation.
next: getting-started.md, cli/index.md, settings.md
---

# Installation

Prenez le fichier sur la [page des téléchargements](../downloads.md). Elle propose d’abord celui de votre système.

## Quel fichier choisir

:::tabs

### Windows

| Fichier                                      | Pour qui                                                                 |
| -------------------------------------------- | ------------------------------------------------------------------------ |
| `u-fetch-<version>-setup.exe`                | La plupart des gens. S’installe pour vous, ou pour tous les utilisateurs |
| `u-fetch-<version>.msi`                      | Les administrateurs qui déploient sur plusieurs machines                 |
| `u-fetch-<version>-windows-x64-portable.zip` | Une clé USB, ou une machine où vous ne pouvez rien installer             |

Pour la version portable, décompressez l’archive et lancez `u-fetch.exe`. Elle garde ses paramètres dans son propre dossier.

### Linux

| Fichier                              | Pour qui                               |
| ------------------------------------ | -------------------------------------- |
| `u-fetch_<version>_amd64.deb`        | Debian, Ubuntu et leurs proches        |
| `u-fetch-<version>.x86_64.rpm`       | Fedora, openSUSE et leurs proches      |
| `u-fetch-<version>-x86_64.AppImage`  | Toute distribution, sans installer     |
| `u-fetch-<version>-linux-x64.tar.gz` | Une archive à décompresser dans `/opt` |

```sh title="Debian, Ubuntu"
sudo apt install ./u-fetch_<version>_amd64.deb
```

:::

## Vérifier le fichier

La page des téléchargements donne l’empreinte SHA-256 de chaque fichier. Comparez-la à celle du fichier reçu :

:::tabs

### Windows

```powershell
Get-FileHash .\u-fetch-<version>-setup.exe
```

### Linux

```sh
sha256sum u-fetch_<version>_amd64.deb
```

:::

## La commande seule

Pour un serveur ou une tâche d’intégration continue, `ufetch-cli-<version>` ne contient que la commande `ufetch`, en un fichier. Voir [Ligne de commande](cli/index.md).

## Vos données

Les paramètres sont dans votre dossier utilisateur, et les collections dans les dossiers que vous choisissez. Désinstaller l’application laisse vos collections en place.
