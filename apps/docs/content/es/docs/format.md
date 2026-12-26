---
summary: Una colección es una carpeta de archivos YAML que puede leer, editar y comparar. El formato 1 está congelado: sus archivos seguirán siendo legibles.
next: format-reference.md, git.md, cli/fmt.md
---

# Formato de archivos

Esta página especifica la versión 1 del formato de una colección. La [referencia del formato](format-reference.md) da todos los campos; las mismas definiciones se publican como JSON Schemas.

## Compatibilidad

El formato 1 está congelado.

- **Un archivo en formato 1 sigue siendo legible** por todas las versiones posteriores de u-fetch.
- **Dentro del formato 1, solo se añade**: un campo opcional, un valor, un tipo de archivo. Un campo nunca se elimina, se renombra ni cambia de sentido.
- **Los campos desconocidos se conservan.** Una versión más antigua que reescribe un archivo conserva los campos que no conoce, al final de su bloque.
- **Un cambio que rompiera estas reglas da un formato 2.** Una versión que no conoce un formato abre sus archivos en solo lectura y lo dice: nunca los daña.
- Un formato posterior vendrá con una conversión: [`ufetch migrate`](cli/migrate.md).

## Árbol

```text
mi-api/                          una colección
├── ufetch.yaml                  manifiesto
├── .gitignore                   excluye .ufetch/ y exports/
├── collection/
│   ├── _folder.yaml             ajustes, variables y autenticación de la colección
│   └── users/
│       ├── _folder.yaml
│       ├── get-user.req.yaml
│       ├── get-user.body.json   cuerpo de más de 64 KB
│       ├── get-user.examples/200-ok.yaml
│       └── get-user.snapshots/reference.yaml
├── environments/
│   ├── staging.yaml
│   └── staging.secrets.age      secretos de equipo, cifrados
├── automations/*.auto.yaml
├── mocks/*.mock.yaml
├── loads/*.load.yaml
├── notes/*.note.yaml            notas del equipo
├── scripts/lib/*.js             scripts compartidos
├── specs/                       OpenAPI, WSDL, esquemas GraphQL
├── exports/                     resultados de las automatizaciones, fuera de Git
└── .ufetch/                     estado local, siempre fuera de Git
```

El tipo de un archivo lo dan su lugar y su extensión, nunca su contenido.

## YAML

Un archivo es un subconjunto estricto de YAML 1.2, en UTF-8:

- Un solo documento, cuya raíz es una tabla.
- Sin anclas, alias, etiquetas ni claves duplicadas: son errores.
- Un escalar no tiene tipo propio; decide el campo. `no` es el texto `no`, nunca `false`.

## Forma canónica

u-fetch escribe siempre un archivo de la misma manera, para que Git muestre solo cambios reales. [`ufetch fmt`](cli/fmt.md) pone cualquier archivo en esta forma.

- Las líneas terminan en LF, el archivo termina con un salto de línea y la sangría es de 2 espacios.
- Las claves siguen el orden de la [referencia](format-reference.md), nunca el alfabeto.
- Un texto de varias líneas es un bloque `|`. Otro texto se escribe sin comillas cuando no hay riesgo; si no, entre comillas dobles.
- Un valor por defecto no se escribe.
- Los comentarios al principio del archivo se conservan. Los demás se pierden cuando la aplicación reescribe el archivo.
- Un archivo nunca contiene una fecha, un resultado o un estado de la pantalla.

## Campos comunes

| Campo    | Regla                                                                                                                         |
| -------- | ----------------------------------------------------------------------------------------------------------------------------- |
| `format` | `1`                                                                                                                           |
| `id`     | Un [ULID](https://github.com/ulid/spec), elegido al crear el elemento y nunca cambiado. Los enlaces lo usan a él, no la ruta. |
| `name`   | El nombre mostrado. El nombre del archivo sale de él.                                                                         |
| `order`  | El lugar entre los vecinos: un texto comparado carácter por carácter. Sin él, los elementos siguen su nombre.                 |

Mover un elemento solo cambia su propio `order`: siempre se puede crear una clave entre otras dos.

## Archivos junto a las solicitudes

Una ruta escrita en un archivo, como `src: ./collection/users/avatar.png`, parte de la raíz de la colección. No puede salir de ella.

## Secretos

Una variable con `secret: true` no tiene `value` en el archivo. Un programa que encuentre uno no debe volver a escribirlo.

`environments/<nombre>.secrets.age` es una tabla YAML de nombres y valores, cifrada con [age](https://age-encryption.org) para los `recipients` de `ufetch.yaml`.

## Notas del equipo

Una nota es un archivo, `notes/<ulid>.note.yaml`: dos personas que escriben a la vez no tienen conflictos. Una respuesta es una nota con `replyTo`.

- `item` es el `id` del elemento al que se refiere; sin él, la nota habla de toda la colección.
- `field` indica un campo, como `url`, `body` o `headers[Accept]`.
- `text` es Markdown. Un enlace a `#item:<id>` cita un elemento y sigue sus cambios de nombre.
- El autor y la fecha no están en el archivo: vienen de Git.

## Esquemas

Cada tipo de archivo tiene un JSON Schema, en una dirección estable: `https://u-fetch.herilanto.com/schemas/request.schema.json`. Para completar el texto en un editor, empiece el archivo con:

```yaml
# yaml-language-server: $schema=https://u-fetch.herilanto.com/schemas/request.schema.json
```
