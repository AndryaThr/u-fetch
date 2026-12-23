# Línea de comandos

`ufetch` funciona sin la aplicación, por ejemplo en una tarea de CI. Lee las mismas colecciones y da los mismos resultados.

```bash
ufetch run ./shop -e staging
```

## Perfiles

Un perfil contiene las opciones de un comando, en YAML o JSON. Sus claves son los nombres largos de las opciones.

```yaml
# ci.profile.yaml
$schema: ./profile.schema.json
command: run
target: ./shop
environment: staging
iterations: 3
delay-request: 500
reporters: [cli, junit]
reporter-junit-export: out/junit.xml
bail: true
```

```bash
ufetch run -p ci.profile.yaml
ufetch -p ci.profile.yaml                     # el perfil indica el comando
ufetch run -p ci.profile.yaml --iterations 1  # gana la línea de comandos
```

Una opción repetible toma una lista. Una opción como `--env-var` toma un objeto. Las rutas parten de la carpeta del perfil.

Gana el valor más fuerte, en este orden: la línea de comandos, una variable como `UFETCH_ITERATIONS`, los perfiles `-p` del último al primero, su perfil predeterminado y, por último, los ajustes de la aplicación.

Un perfil nunca contiene secretos. Indique el nombre de una variable del sistema: `env-var-from-env: { apiKey: API_KEY }`.

## Códigos de salida

- `0`: éxito.
- `1`: falló una solicitud, una prueba o el comando.
- `2`: una opción o un perfil no es válido. No se envió nada.
- `130`: detenido con Ctrl+C.

## Fusión con git

La aplicación puede declarar `ufetch` como driver de fusión de un repositorio (herramienta Git, «Instalar el driver de fusión»). `git merge` fusiona entonces los archivos de la colección campo por campo: solo un campo modificado en ambos lados es un conflicto.

El archivo `.gitattributes` se incluye en un commit con la colección, pero git nunca comparte el comando en sí. Declárelo una vez en cada clon, por ejemplo en una tarea de CI:

```bash
git config merge.ufetch.driver "ufetch merge-driver %O %A %B %P"
git merge feature
```

## Opciones comunes

<!-- options -->

- `-p`, `--profile <profile>`: Lee opciones de un perfil: un archivo o el nombre de uno de sus perfiles. Repetible, gana el último.
- `--lang <en|fr|es>`: Idioma de los mensajes.
- `--output-format <human|json|jsonl>`: Formato del resultado: texto, un documento JSON o un objeto JSON por línea. [human]
- `--no-color`: Muestra sin colores.
- `-q`, `--quiet`: Muestra solo el resultado y los fallos.
- `-v`, `--verbose`: Muestra más detalles.
- `-h`, `--help`: Muestra esta ayuda.
- `-V`, `--version`: Muestra la versión.

<!-- /options -->
