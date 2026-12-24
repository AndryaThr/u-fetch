# `ufetch mock`

Sirve un mock local de su API desde los ejemplos de sus solicitudes, la especificación OpenAPI vinculada y las reglas `mocks/*.mock.yaml`. Solo se usa la interfaz de bucle local salvo que `--host` indique otra cosa.

```bash
ufetch mock --collection ./shop
ufetch mock --collection ./shop --port 4011
ufetch mock --collection ./shop --record https://api.example.com
```

## Reglas

Una regla asocia una solicitud (método, ruta con `:id` o `{id}`, parámetros, cabeceras, JSONPath del cuerpo) a un ejemplo, un estado, cabeceras o un cuerpo plantilla. `{{request.body.$.name}}`, `{{request.path.id}}` y los generadores faker (`{{$randomFirstName}}`) se renderizan en cada solicitud; `chaos` añade latencia, errores y cortes.

```yaml
format: 1
id: CREATE_USER
name: Create user
match:
  method: POST
  path: /users/:id
  body: $.name
respond:
  status: 201
  body: '{"id": "{{request.path.id}}", "name": "{{request.body.$.name}}"}'
delayMs: 20
chaos:
  errorRate: 0.05
  errorStatus: 503
```

## Grabación

Con `--record`, el mock se sitúa delante de la API real: cada respuesta se escribe como ejemplo de la solicitud correspondiente (o de una nueva solicitud en `collection/mocked/`). Vuelva a lanzarlo sin `--record` para reproducirlas.

## Options

<!-- options -->

Sirve un mock local desde los ejemplos, las specs y las reglas de mock.

**Opciones**

- `-c`, `--collection <collection>`: Colección a servir: una carpeta o un nombre conocido. [.]
- `--port <port>`: Puerto del servidor de mock. 0 elige uno libre. [4011]
- `--host <host>`: Interfaz de escucha. Por defecto 127.0.0.1 (solo local). [127.0.0.1]
- `--record <record>`: API real a la que reenviar: cada respuesta se registra como ejemplo.

<!-- /options -->
