# `ufetch mcp`

Gives AI agents (Claude Code, Claude Desktop and others) access to your collections through the [MCP](https://modelcontextprotocol.io) protocol: read requests, send them, run automations. Everything stays on your computer, and secret values are never shown to the agent.

```bash
claude mcp add shop -- ufetch mcp --workspace ./shop
ufetch mcp --workspace ./shop --mode read-only
ufetch mcp --http --port 7341
```

In the configuration of the client:

```json
{
  "mcpServers": {
    "shop": { "command": "ufetch", "args": ["mcp", "--workspace", "/path/to/shop"] }
  }
}
```

## Permissions

- `read-only`: list and read, send nothing.
- `execute` (default): also send requests and run automations.
- `write`: also create, change and delete files, with your approval each time.

The `mcp` section of `ufetch.yaml` sets these permissions; `--mode` overrides it.

```yaml
mcp:
  mode: execute
  environments: [Dev, Staging]
  readOnlyEnvironments: [Staging]
  allowedHosts: [api.example.com]
  confirm: [write, delete, protected]
```

- A protected environment is open to agents only if `environments` lists it.
- In a read-only environment, only GET, HEAD and OPTIONS are sent.
- A request written or changed by an agent only reaches the hosts of your environments, `localhost` and `allowedHosts`.
- Until the collection is approved, this section can reduce the permissions, not extend them.

## Specifications

Agents can also read the OpenAPI and AsyncAPI files in the `specs/` folder: `check_spec` checks one, and `sync_from_spec` (`write` mode) brings its changes into the requests, leaving scripts and examples alone.

## HTTP

`--http` listens on `127.0.0.1` and prints the address and a token, which changes at each start. Web pages are refused. The app offers the same server in its settings.

## Options

<!-- options -->

Lets AI agents list and send the requests of a collection, as an MCP server.

**Options**

- `-w`, `--workspace <workspace>`: Collection to expose: a folder or a known name. Repeatable. By default, the current folder. [.]
- `--mode <read-only|execute|write>`: What agents may do. By default, the “mcp” section of ufetch.yaml, else execute.
- `--http`: Listens on 127.0.0.1 instead of standard input and output.
- `--port <port>`: Port of the HTTP mode. 0 picks a free one. [7341]
- `--env-var <env-var>`: Sets an environment variable of the request: name=value. Repeatable.
- `--env-var-from-env <env-var-from-env>`: Sets a secret variable from a system variable: name=VARIABLE. Repeatable.
- `--trust`: Allows the scripts for this run only.

<!-- /options -->
