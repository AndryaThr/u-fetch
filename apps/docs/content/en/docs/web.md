# Web version

The [web app](https://u-fetch.herilanto.com/app/) runs entirely in your browser: no account, and no server that sees your data. Once opened, it works offline and can be installed like an app.

## Where collections live

- **In the browser**: a private storage of this browser. Clearing the site data deletes it, and private browsing keeps nothing: export your collections regularly.
- **Folder on this computer** (Chrome, Edge): a real folder, which the desktop app can open too. The browser asks for your permission at each visit, unless you grant it for good.

Only one tab at a time can open u-fetch.

## What is missing

These features are shown, but need the free [desktop app](../downloads.md). The **(i)** button at the bottom left lists them.

- **Git**: open a repository, commit, synchronize.
- **Plugins**.
- **Capture proxy**.
- **Load tests**.
- **gRPC** and **MCP**.

## What a browser does not allow

To lift these limits without the desktop app, connect the page to the `ufetch serve` agent, which runs on your computer, or to a team relay.

| Function                                                   | Browser alone             | With a relay              | With the agent |
| ---------------------------------------------------------- | ------------------------- | ------------------------- | -------------- |
| API that does not allow browsers (CORS)                    | no                        | yes                       | yes            |
| `Cookie`, `Host`, `Origin` and other reserved headers      | no                        | yes                       | yes            |
| Client certificates, proxies, HTTP version, NTLM, Kerberos | no                        | no                        | yes            |
| Detailed timings                                           | if the server allows it   | partial                   | yes            |
| WebSocket, event streams                                   | without handshake headers | without handshake headers | yes            |
| gRPC, MQTT over TCP, git over SSH                          | no                        | no                        | yes            |

With the agent, every feature of the previous list comes back; with a relay, only git over HTTPS. The agent and the relay are described in [`ufetch serve`](cli/serve.md).

## Secrets

A browser has no system keychain: secrets and tokens go to an encrypted vault. You choose its passphrase the first time, and type it again at each visit. A lost passphrase cannot be recovered.

## OAuth 2 sign-in

The provider sends you back to `callback.html`, in the folder of the app (`https://u-fetch.herilanto.com/app/callback.html`): add this address to the redirect addresses of your OAuth client.
