# `ufetch mcp`

Da a los agentes de IA (Claude Code, Claude Desktop, etc.) acceso a sus colecciones mediante el protocolo [MCP](https://modelcontextprotocol.io): leer las solicitudes, enviarlas y ejecutar automatizaciones. Todo permanece en su ordenador y los valores secretos nunca se muestran al agente.

```bash
claude mcp add shop -- ufetch mcp --workspace ./shop
ufetch mcp --workspace ./shop --mode read-only
ufetch mcp --http --port 7341
```

En la configuración del cliente:

```json
{
  "mcpServers": {
    "shop": { "command": "ufetch", "args": ["mcp", "--workspace", "/path/to/shop"] }
  }
}
```

## Permisos

- `read-only`: listar y leer, sin enviar nada.
- `execute` (por defecto): también enviar solicitudes y ejecutar automatizaciones.
- `write`: también crear, modificar y eliminar archivos, con su aprobación cada vez.

La sección `mcp` de `ufetch.yaml` define estos permisos; `--mode` tiene prioridad.

```yaml
mcp:
  mode: execute
  environments: [Dev, Staging]
  readOnlyEnvironments: [Staging]
  allowedHosts: [api.example.com]
  confirm: [write, delete, protected]
```

- Un entorno protegido solo se abre a los agentes si `environments` lo cita.
- En un entorno de solo lectura, solo se envían GET, HEAD y OPTIONS.
- Una solicitud escrita o modificada por un agente solo alcanza los hosts de sus entornos, `localhost` y `allowedHosts`.
- Mientras la colección no esté aprobada, esta sección puede reducir los permisos, no ampliarlos.

## Especificaciones

Los agentes también pueden leer los archivos OpenAPI y AsyncAPI de la carpeta `specs/`: `check_spec` revisa uno y `sync_from_spec` (modo `write`) lleva sus cambios a las solicitudes, sin tocar los scripts ni los ejemplos.

## HTTP

`--http` escucha en `127.0.0.1` y muestra la dirección y un token, que cambia en cada inicio. Las páginas web se rechazan. La aplicación ofrece el mismo servidor en sus ajustes.

## Opciones

<!-- options -->

Permite a agentes de IA listar y enviar las solicitudes de una colección, como servidor MCP.

**Opciones**

- `-w`, `--workspace <workspace>`: Colección que exponer: una carpeta o un nombre conocido. Repetible. Por defecto, la carpeta actual. [.]
- `--mode <read-only|execute|write>`: Lo que pueden hacer los agentes. Por defecto, la sección «mcp» de ufetch.yaml; si no, execute.
- `--http`: Escucha en 127.0.0.1 en lugar de la entrada y la salida estándar.
- `--port <port>`: Puerto del modo HTTP. 0 elige uno libre. [7341]
- `--env-var <env-var>`: Define una variable de entorno de la solicitud: nombre=valor. Repetible.
- `--env-var-from-env <env-var-from-env>`: Define una variable secreta desde una variable del sistema: nombre=VARIABLE. Repetible.
- `--trust`: Autoriza los scripts solo para esta ejecución.

<!-- /options -->
