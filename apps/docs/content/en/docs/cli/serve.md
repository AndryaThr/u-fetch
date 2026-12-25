# `ufetch serve`

Runs u-fetch in your browser: the command serves the web interface on this computer and does the work for it. Requests, git over SSH, gRPC, MQTT, client certificates, proxies, scripts and the system keychain work as in the desktop application.

```bash
ufetch serve
ufetch serve --port 8080
```

Open the link shown in the terminal. It holds a token, new at each start.

## Security

- The agent listens on `127.0.0.1` only: no other computer can reach it.
- A page from another address is refused, even if it knows the token.
- Whoever has the link can act for you, with your files and your secrets. Do not share it.

## Web version hosted elsewhere

If your team hosts the web version, allow its address:

```bash
ufetch serve --allow-origin https://fetch.example.com
```

## Team relay

A browser on its own only reaches the APIs that allow it (CORS). When not everyone can run an agent, one server can forward the requests of the whole team:

```bash
ufetch serve --relay --port 7717 --allowed-hosts "api.example.com,*.internal.example.com" --tokens team.txt
```

`team.txt` holds one member per line, a name then a token of at least 20 characters:

```text
# openssl rand -hex 24
ada 3f9c1d0b7a5e4c2f8d6b1a0e9c7f5d3b
```

Each member opens `https://relay.example.com/#relay=<their token>` once; the browser remembers it.

- The relay only forwards HTTP requests, git over HTTPS included. It runs no command, reads no file and holds no secret of the team. WebSocket, gRPC and MQTT do not go through it.
- It only reaches the hosts of `--allowed-hosts`, redirects included. A host without a port allows 80 and 443.
- It writes one line per request: the date, the member, the method, the address without its query, and the result.
- It speaks plain HTTP. Put an HTTPS proxy in front of it: browsers refuse the web version without HTTPS, and the tokens must not travel in clear.
- To remove a member, delete their line and restart the relay.

## Files

A browser does not reveal where a folder is. When u-fetch asks for one, type its path. Saved files go to the browser's downloads.

## Options

<!-- options -->

Serves the web interface on this computer, with everything the desktop application can do.

**Options**

- `--port <port>`: Port of the agent. 0 picks a free one. [7717]
- `--allow-origin <allow-origin>`: Other web address allowed to use the agent, such as https://fetch.example.com. Repeatable.
- `--relay`: Run a team relay instead: it only forwards HTTP requests, for members who have a token and to the hosts in --allowed-hosts.
- `--host <host>`: Address the relay listens on. [0.0.0.0]
- `--allowed-hosts <allowed-hosts>`: Host the relay may reach: api.example.com, *.example.com or host:port. Repeatable, or separated by commas.
- `--tokens <tokens>`: File of the members of the team, one per line: a name, a space, a token of at least 20 characters.

<!-- /options -->
