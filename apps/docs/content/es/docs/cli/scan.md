# `ufetch scan`

Detecta tokens, claves y contraseñas antes de que lleguen a git. El comando lee los archivos indicados (la carpeta actual por defecto) o los archivos preparados en git, muestra cada detección con su huella y sale con el código 1 en cuanto encuentra un secreto. El valor del secreto nunca se muestra.

```bash
ufetch scan ./shop
ufetch scan --staged
ufetch scan collection --output-format json
```

Un falso positivo conocido se exime con su huella en el manifiesto:

```yaml
secretScan:
  allow:
    - 6eb1df844199cb7e2fa1c091fa942d4a9f06860686f013ac2019a2a2fdb3f4eb
```

## Hook de git

`ufetch scan --staged` sirve en el hook pre-commit de una colección para bloquear un commit:

```sh
#!/bin/sh
ufetch scan --staged
```

Copia este script en `.git/hooks/pre-commit` (o configura `core.hooksPath`) y hazlo ejecutable. La aplicación también analiza antes de sus propios commits cuando `git.scanBeforeCommit` está activado (lo está por defecto). En el propio repositorio de u-fetch, `cargo xtask hooks` instala los hooks del proyecto.

## Opciones

<!-- options -->

Detecta secretos en archivos o en el índice de git.

**Argumentos**

- `paths`: Archivos o carpetas que analizar. Por defecto, la carpeta actual.

**Opciones**

- `--staged`: Analiza solo los archivos preparados en git.

<!-- /options -->
