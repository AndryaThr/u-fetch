# `ufetch fmt`

Ordena las claves y alinea los archivos, como hace la aplicación al guardar. `--check` sirve para una tarea de CI o un hook de git.

```bash
ufetch fmt ./shop
ufetch fmt ./shop --check
```

## Opciones

<!-- options -->

Reescribe los archivos de una colección en su forma estándar.

**Argumentos**

- `target`: Colección, carpeta o archivo: una ruta o un nombre conocido. [.]

**Opciones**

- `--check`: No cambia nada y falla si un archivo no está en su forma estándar.

<!-- /options -->
