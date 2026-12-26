---
summary: Answer in place of an API that does not exist yet, from the examples of your requests or an OpenAPI description. Only this computer can reach it.
badge: desktop
next: cli/mock.md, import-export.md, scripts.md
---

# Mock server

The mock server answers in place of an API that does not exist yet, or that you do not want to call. It only listens on this computer.

1. Save examples in your requests, or link an OpenAPI specification to the collection.
2. In a terminal, run [`ufetch mock --collection <folder>`](cli/mock.md).
3. Use its address as `baseUrl` in an environment.

## What it answers

In this order: a rule of `mocks/*.mock.yaml`, an example of the matching request, then a response generated from the specification.

A rule matches the method, the path, the query, the headers or a value of the body, and builds the response from the request:

```yaml
format: 1
id: 01JFQ43A1B2C3D4E5F6G7H8J9K
name: Create user
match:
  method: POST
  path: /users
  body: $.name
respond:
  status: 201
  body: '{"id": "{{$guid}}", "name": "{{request.body.$.name}}"}'
```

## Failures on purpose

`chaos` adds a latency, answers with an error for a share of the requests, or cuts the connection. Use it to check that your program copes with a slow or broken server.

## Real time

A rule can also describe a WebSocket, SSE or Socket.IO server: replies to messages, periodic messages, or the replay of a recorded session.

The same server runs from the command line, and can record a real API: see [`ufetch mock`](cli/mock.md).
