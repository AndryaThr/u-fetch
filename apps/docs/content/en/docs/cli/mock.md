# `ufetch mock`

Serves a local mock of your API from the examples of your requests, the linked OpenAPI specification and the `mocks/*.mock.yaml` rules. Only the loopback interface is used unless `--host` says otherwise.

```bash
ufetch mock --collection ./shop
ufetch mock --collection ./shop --port 4011
ufetch mock --collection ./shop --record https://api.example.com
```

## Rules

A rule matches a request (method, path with `:id` or `{id}`, query, headers, JSONPath in the body) and serves an example, a status, headers or a template body. `{{request.body.$.name}}`, `{{request.path.id}}` and the faker generators (`{{$randomFirstName}}`) are rendered for each request; `chaos` adds latency, errors and dropped connections.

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

## Recording

With `--record`, the mock stands in front of the real API: each response is written as an example of the matching request (or of a new request in `collection/mocked/`). Start it again without `--record` to replay them.

## Options

<!-- options -->

Serves a local mock from examples, specs and mock rules.

**Options**

- `-c`, `--collection <collection>`: Collection to serve: a folder or a known name. [.]
- `--port <port>`: Port of the mock server. 0 picks a free one. [4011]
- `--host <host>`: Interface to listen on. By default 127.0.0.1 (local only). [127.0.0.1]
- `--record <record>`: Real API to proxy: each response is recorded as an example.

<!-- /options -->
