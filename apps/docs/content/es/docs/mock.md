---
summary: Responda en lugar de una API que aún no existe, a partir de los ejemplos de sus peticiones o de una descripción OpenAPI. Solo este ordenador puede llamarla.
badge: desktop
next: cli/mock.md, import-export.md, scripts.md
---

# Servidor mock

El servidor mock responde en lugar de una API que todavía no existe, o que no quiere llamar. Solo escucha en este ordenador.

1. Guarde ejemplos en sus solicitudes, o vincule una especificación OpenAPI a la colección.
2. En un terminal, ejecute [`ufetch mock --collection <carpeta>`](cli/mock.md).
3. Ponga su dirección en `baseUrl`, en un entorno.

## Qué responde

En este orden: una regla de `mocks/*.mock.yaml`, un ejemplo de la solicitud correspondiente y, por último, una respuesta generada según la especificación.

Una regla reconoce el método, la ruta, los parámetros, las cabeceras o un valor del cuerpo, y construye la respuesta a partir de la solicitud:

```yaml
format: 1
id: 01JFQ43A1B2C3D4E5F6G7H8J9K
name: Crear un usuario
match:
  method: POST
  path: /users
  body: $.name
respond:
  status: 201
  body: '{"id": "{{$guid}}", "name": "{{request.body.$.name}}"}'
```

## Fallos a propósito

`chaos` añade una latencia, responde con un error a una parte de las solicitudes o corta la conexión. Úselo para comprobar que su programa soporta un servidor lento o averiado.

## Tiempo real

Una regla también puede describir un servidor WebSocket, SSE o Socket.IO: respuestas a los mensajes, mensajes periódicos o repetición de una sesión grabada.

El mismo servidor se lanza desde la línea de comandos y puede grabar una API real: vea [`ufetch mock`](cli/mock.md).
