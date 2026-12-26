---
summary: Record the traffic of a browser, an application or an emulator, then turn the exchanges you choose into requests.
badge: desktop
next: import-export.md, requests.md, settings.md
---

# Capture traffic

The capture proxy records the HTTP exchanges of a browser, an application or an emulator. You then choose which ones become requests of the collection.

## Capture

1. Open a collection, then the **Capture proxy** tool, and click **Start**.
2. Set the address shown (`http://127.0.0.1:8899` by default) as the HTTP and HTTPS proxy of the program to observe.
3. Use that program: the exchanges appear as they happen. You can filter by URL, method, status and content.
4. Tick the exchanges you need, then click **Import the selection…**.

The protocol is recognized: HTTP, GraphQL, SOAP, WebSocket and event streams (SSE). The messages received are saved with the request.

The proxy only listens on this computer. Closing the window does not stop it; quitting u-fetch stops it and erases the capture.

## Read HTTPS traffic

The observed program must trust the certificate authority created on your computer. Nothing is installed without your consent:

- **Install in the system** adds it to the certificate store, after a confirmation. **Remove from the system** takes it out: do it when you are done.
- **Save the certificate…** gives a `.crt` file to add to a single program: a browser profile, an emulator.

The key of this authority is specific to your computer and stays in its keychain.

## Credentials

On import, identification headers (`Authorization`, `Cookie`, API keys) become secret variables of a new environment: their values go to the keychain, not to the files. Passwords sent in a body stay in the request: check the preview.

A **HAR** export holds the exchanges as they are, cookies and tokens included.

## Settings

In **Settings › Capture proxy**: the port, the ignored hosts (neither decrypted nor recorded, for example `["*.bank.com"]`) and the size beyond which a recorded body is cut.

## Limits

- Applications that only accept their own certificate (certificate pinning) refuse the connection: add their host to the ignored hosts.
- The proxy reaches servers directly, without the proxy configured for your requests.
- The binary body of a request is kept neither in the HAR nor in the import.
- HTTP/3 is not captured: browsers fall back to HTTP/2 behind a proxy.
