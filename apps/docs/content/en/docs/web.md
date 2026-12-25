# Web version

u-fetch also runs entirely in a browser: same screens, same files, no account, no server that sees your data. Once opened, it works offline and can be installed as an application.

## Where collections live

- **In the browser**: a private storage of this browser. The bottom bar shows the space used. Clearing the site data deletes it: push your collections to a git repository.
- **Folder on this computer** (Chrome, Edge): a real folder, which the desktop application can open too. The browser asks for your permission again at each visit, unless you allow it for good.

Only one tab at a time can open u-fetch.

## Secrets

A browser has no system keychain: secrets, OAuth tokens and git accounts go into an encrypted vault. You choose its passphrase the first time, and type it again at each visit. A lost passphrase cannot be recovered.

## Git

Clone and push over HTTPS with an access token. SSH needs the agent: your private keys never enter the browser. Most forges do not allow browsers to reach their repositories directly: use the agent or a team relay.

The settings “Fetch automatically” and “Sync after each commit”, off by default, keep a copy in the remote repository without having to think of it.

## OAuth 2 sign-in

The provider redirects to `callback.html` at the address of the site (`https://<site>/callback.html`): add this address to the redirect addresses of your OAuth client.

## What a browser does not allow

| Function                                                     | Browser alone             | With a relay              | With the agent |
| ------------------------------------------------------------ | ------------------------- | ------------------------- | -------------- |
| API that does not allow browsers (CORS)                      | no                        | yes                       | yes            |
| `Cookie`, `Host`, `Origin` and other reserved headers        | no                        | yes                       | yes            |
| Client certificates, proxies, HTTP version, NTLM, Kerberos   | no                        | no                        | yes            |
| Detailed timings                                             | if the server allows it   | partial                   | yes            |
| WebSocket, event streams                                     | without handshake headers | without handshake headers | yes            |
| gRPC, MQTT over TCP, git over SSH                            | no                        | no                        | yes            |
| MCP servers, mock server, capture proxy, load tests, plugins | no                        | no                        | yes            |

The agent and the relay are described in [`ufetch serve`](cli/serve.md).
