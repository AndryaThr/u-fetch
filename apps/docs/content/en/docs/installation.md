---
summary: Choose the file for your system on the downloads page, check it, then install it. The portable version needs no installation.
next: getting-started.md, cli/index.md, settings.md
---

# Installation

Take the file on the [downloads page](../downloads.md). It offers the one for your system first.

## Which file to choose

:::tabs

### Windows

| File                                         | For whom                                          |
| -------------------------------------------- | ------------------------------------------------- |
| `u-fetch-<version>-setup.exe`                | Most people. Installs for you, or for all users   |
| `u-fetch-<version>.msi`                      | Administrators who deploy to several machines     |
| `u-fetch-<version>-windows-x64-portable.zip` | A USB key, or a machine where you may not install |

To use the portable version, extract the archive and start `u-fetch.exe`. It keeps its settings in its own folder.

### Linux

| File                                 | For whom                             |
| ------------------------------------ | ------------------------------------ |
| `u-fetch_<version>_amd64.deb`        | Debian, Ubuntu and their relatives   |
| `u-fetch-<version>.x86_64.rpm`       | Fedora, openSUSE and their relatives |
| `u-fetch-<version>-x86_64.AppImage`  | Any distribution, without installing |
| `u-fetch-<version>-linux-x64.tar.gz` | An archive to extract in `/opt`      |

```sh title="Debian, Ubuntu"
sudo apt install ./u-fetch_<version>_amd64.deb
```

:::

## Check the file

The downloads page gives the SHA-256 checksum of each file. Compare it with the one of the file you received:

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

## The command alone

For a server or a continuous integration job, `ufetch-cli-<version>` holds only the `ufetch` command, in one file. See [Command line](cli/index.md).

## Your data

Settings are in your user folder, and collections in the folders you choose. Uninstalling the application leaves your collections in place.
