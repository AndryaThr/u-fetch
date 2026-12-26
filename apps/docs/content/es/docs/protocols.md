---
summary: GraphQL, WebSocket, SSE, Socket.IO, MQTT, gRPC, SOAP, modelos de lenguaje y MCP comparten variables, autenticación e historial con las peticiones HTTP.
badge: desktop
next: requests.md, authentication.md, mock.md
---

# Protocolos

Elija el tipo al crear una solicitud. Cada tipo tiene su propia extensión de archivo, y comparte variables, autenticación y scripts con los demás.

## GraphQL

Escriba la consulta, las variables y el nombre de la operación. El esquema viene del servidor (introspección) o de un archivo SDL de la colección; permite completar el texto y comprueba las respuestas. Las suscripciones usan WebSocket o SSE, y los archivos `multipart`.

## SOAP

Importe un WSDL para obtener una solicitud por operación, con un sobre de ejemplo. Las respuestas se muestran como un árbol; una Fault hace fallar la solicitud, salvo si la acepta. Se admiten WS-Security (nombre de usuario, marca de tiempo, firma, cifrado, SAML), WS-Addressing y los adjuntos.

## WebSocket

Guarde mensajes, envíelos a mano o al abrir la conexión, y siga el intercambio en el registro. La conexión puede restablecerse sola. Se admiten los subprotocolos, STOMP y JSON-RPC.

## Server-sent events

Toda solicitud que responde con `text/event-stream` muestra sus eventos a medida que llegan. Una solicitud `.sse.yaml` puede conservar solo algunos tipos de eventos, y unir los fragmentos de un texto.

## Socket.IO

Versiones 2, 3 y 4 del protocolo, con confirmaciones, namespaces y el parser MessagePack.

## gRPC

Los métodos vienen de un archivo `.proto` o de la reflexión del servidor. Se admiten los cuatro tipos de llamadas, con metadatos, plazos y detalle del estado.

## MQTT

Versiones 3.1.1 y 5, por TCP, TLS o WebSocket, con suscripciones, mensajes retenidos, calidad de servicio y última voluntad.

## MCP

Pruebe un servidor Model Context Protocol: herramientas, recursos y prompts. Un servidor lanzado como programa en su ordenador pide la aprobación de la colección, porque es el archivo quien elige el programa.

## Modelos de lenguaje

Envíe una conversación a OpenAI, Anthropic, Ollama o una API compatible con OpenAI. La respuesta se muestra a medida que llega, con sus tokens y un coste estimado. Una herramienta pedida por el modelo nunca se ejecuta.

## Versiones de HTTP

HTTP/1.1, HTTP/2 y HTTP/3. Por defecto se usa la mejor versión anunciada por el servidor.
