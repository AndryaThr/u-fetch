---
summary: Use the essentials of u-fetch in a browser, without an account. A browser limits which APIs it may call; the desktop application has no such limit.
next: browser-limits.md, cli/serve.md, installation.md
---

# Web version

The [web app](https://u-fetch.herilanto.com/app/) runs entirely in your browser: no account, and no server that sees your data. Once opened, it works offline and can be installed like an app.

## Where collections live

- **In the browser**: a private storage of this browser. Clearing the site data deletes it, and private browsing keeps nothing: export your collections regularly.
- **Folder on this computer** (Chrome, Edge): a real folder, which the desktop app can open too. The browser asks for your permission at each visit, unless you grant it for good.

Only one tab at a time can open u-fetch.

## What the web version does

The web version keeps to the essentials:

- collections and folders, HTTP requests with their parameters, headers and body;
- **authentication**: none, Basic, Bearer, API key and OAuth 2;
- variables and environments, response, history, search, import and export.

Everything else is in the [desktop app](../downloads.md), free: automations, scripts and tests, real time, GraphQL, gRPC, SOAP, language models, MCP, load tests, capture, plugins, git, environment matrix, connection inspection and advanced settings. The **(i)** button at the bottom left recalls the list.

A collection that uses these features opens all the same, and nothing in it is lost:

- an item of another kind is marked “desktop only”, and its file does not change;
- a request that has scripts or tests says so, and is sent without running them;
- a request whose authentication is missing here is not sent, and says why.

## What a browser does not allow

To lift these limits without the desktop app, connect the page to the `ufetch serve` agent, which runs on your computer, or to a team relay.

| Function                                                   | Browser alone           | With a relay | With the agent |
| ---------------------------------------------------------- | ----------------------- | ------------ | -------------- |
| API that does not allow browsers (CORS)                    | no                      | yes          | yes            |
| `Cookie`, `Host`, `Origin` and other reserved headers      | no                      | yes          | yes            |
| Client certificates, proxies, HTTP version, NTLM, Kerberos | no                      | no           | yes            |
| Detailed timings                                           | if the server allows it | partial      | yes            |

With the agent, the page is the complete application. With a relay, it stays the web version: the relay only reaches the APIs that refuse browsers. Both are described in [`ufetch serve`](cli/serve.md).

## Secrets

A browser has no system keychain: secrets and tokens go to an encrypted vault. You choose its passphrase the first time, and type it again at each visit. A lost passphrase cannot be recovered.

## OAuth 2 sign-in

The provider sends you back to `callback.html`, in the folder of the app (`https://u-fetch.herilanto.com/app/callback.html`): add this address to the redirect addresses of your OAuth client.

## Host it yourself

Each version comes with `u-fetch-web-<version>.zip`, on [GitHub](https://github.com/AndryaThr/u-fetch/releases): unzip it into a folder of any web server, over HTTPS. There is nothing else to run, and the page isolates itself if your server sends no particular header. With these, it does so from the first visit:

:::tabs

### nginx

```nginx
location /u-fetch/ {
  add_header Cross-Origin-Opener-Policy   "same-origin"     always;
  add_header Cross-Origin-Embedder-Policy "require-corp"    always;
  add_header Content-Security-Policy      "frame-ancestors 'self'" always;
  add_header X-Content-Type-Options       "nosniff"         always;
  add_header Referrer-Policy              "no-referrer"     always;
  add_header Cache-Control                "no-cache"        always;
}
```

### Caddy

```caddyfile
header /u-fetch/* {
  Cross-Origin-Opener-Policy "same-origin"
  Cross-Origin-Embedder-Policy "require-corp"
  Content-Security-Policy "frame-ancestors 'self'"
  X-Content-Type-Options "nosniff"
  Referrer-Policy "no-referrer"
  Cache-Control "no-cache"
}
```

:::

`no-cache` does not forbid keeping the files: the browser checks that they are current, `sw.js` first, so that a new version arrives at once.

The page sends its feedback to your own server, which does not expect any. To hide the form, write `off` in `index.html`:

```html
<meta name="u-fetch-feedback" content="off" />
```
