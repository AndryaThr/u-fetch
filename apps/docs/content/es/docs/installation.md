---
summary: Elija el archivo de su sistema en la página de descargas, compruébelo e instálelo. La versión portátil no necesita instalación.
next: getting-started.md, cli/index.md, settings.md
---

# Instalación

Tome el archivo en la [página de descargas](../downloads.md). Primero ofrece el de su sistema.

## Qué archivo elegir

:::tabs

### Windows

| Archivo                                      | Para quién                                                               |
| -------------------------------------------- | ------------------------------------------------------------------------ |
| `u-fetch-<version>-setup.exe`                | La mayoría de la gente. Se instala para usted, o para todos los usuarios |
| `u-fetch-<version>.msi`                      | Administradores que despliegan en varios equipos                         |
| `u-fetch-<version>-windows-x64-portable.zip` | Una memoria USB, o un equipo donde no puede instalar nada                |

Para la versión portátil, descomprima el archivo e inicie `u-fetch.exe`. Guarda sus ajustes en su propia carpeta.

### Linux

| Archivo                              | Para quién                             |
| ------------------------------------ | -------------------------------------- |
| `u-fetch_<version>_amd64.deb`        | Debian, Ubuntu y afines                |
| `u-fetch-<version>.x86_64.rpm`       | Fedora, openSUSE y afines              |
| `u-fetch-<version>-x86_64.AppImage`  | Cualquier distribución, sin instalar   |
| `u-fetch-<version>-linux-x64.tar.gz` | Un archivo para descomprimir en `/opt` |

```sh title="Debian, Ubuntu"
sudo apt install ./u-fetch_<version>_amd64.deb
```

:::

## Comprobar el archivo

La página de descargas da la huella SHA-256 de cada archivo. Compárela con la del archivo recibido:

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

## Solo el comando

Para un servidor o una tarea de integración continua, `ufetch-cli-<version>` contiene solo el comando `ufetch`, en un archivo. Vea [Línea de comandos](cli/index.md).

## Sus datos

Los ajustes están en su carpeta de usuario, y las colecciones en las carpetas que usted elige. Desinstalar la aplicación deja sus colecciones en su sitio.
