# `ufetch configure`

Indique las opciones del propio comando. Un perfil existente se completa. Un argumento como el destino se indica por su nombre: `--target ./shop`.

```bash
ufetch configure ci.profile.yaml --command run --environment staging --bail
ufetch configure ci.profile.yaml --iterations 5
ufetch configure --default --command run --reporters cli
```

## Opciones

<!-- options -->

Escribe un perfil con las opciones indicadas.

**Argumentos**

- `file`: Perfil que se escribirá, en YAML o JSON.

**Opciones**

- `--command <command>`: Comando del perfil. Sus opciones se pueden indicar entonces aquí.
- `--from <from>`: Parte de un perfil existente.
- `--default`: Escribe su perfil predeterminado, aplicado a todos los comandos.

<!-- /options -->
