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

## Files

A browser does not reveal where a folder is. When u-fetch asks for one, type its path. Saved files go to the browser's downloads.

## Options

<!-- options -->

Serves the web interface on this computer, with everything the desktop application can do.

**Options**

- `--port <port>`: Port of the agent. 0 picks a free one. [7717]
- `--allow-origin <allow-origin>`: Other web address allowed to use the agent, such as https://fetch.example.com. Repeatable.

<!-- /options -->
