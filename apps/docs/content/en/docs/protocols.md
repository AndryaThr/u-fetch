---
summary: GraphQL, WebSocket, SSE, Socket.IO, MQTT, gRPC, SOAP, language models and MCP share the variables, authentication and history of HTTP requests.
badge: desktop
next: requests.md, authentication.md, mock.md
---

# Protocols

Choose the type when you create a request. Each type has its own file extension, and shares variables, authentication and scripts with the others.

## GraphQL

Write the query, the variables and the operation name. The schema comes from the server (introspection) or from an SDL file of the collection; it gives completion and checks the responses. Subscriptions use WebSocket or SSE, and files use `multipart`.

## SOAP

Import a WSDL to get one request per operation, with an example envelope. Responses are shown as a tree; a Fault makes the request fail unless you accept it. WS-Security (user name, timestamp, signature, encryption, SAML), WS-Addressing and attachments are supported.

## WebSocket

Save messages, send them by hand or when the connection opens, and follow the exchange in the log. The connection can reconnect by itself. Subprotocols, STOMP and JSON-RPC are supported.

## Server-sent events

Any request that answers with `text/event-stream` shows its events as they arrive. An `.sse.yaml` request can keep some event types only, and join the fragments of a text.

## Socket.IO

Versions 2, 3 and 4 of the protocol, with acknowledgements, namespaces and the MessagePack parser.

## gRPC

Methods come from a `.proto` file or from the reflection of the server. The four kinds of calls are supported, with metadata, deadlines and status details.

## MQTT

Versions 3.1.1 and 5, over TCP, TLS or WebSocket, with subscriptions, retained messages, quality of service and a last will.

## MCP

Test a Model Context Protocol server: tools, resources and prompts. A server started as a program on your computer needs the approval of the collection, since the file chooses which program runs.

## Language models

Send a conversation to OpenAI, Anthropic, Ollama or an API compatible with OpenAI. The answer is shown as it arrives, with its tokens and an estimated cost. A tool requested by the model is never run.

## HTTP versions

HTTP/1.1, HTTP/2 and HTTP/3. By default, the best version announced by the server is used.
