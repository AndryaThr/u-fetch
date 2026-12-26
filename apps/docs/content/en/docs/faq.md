# Questions and answers

## Do I need an account?

No. There is no account and no telemetry, and your collections and requests never go through a server of ours. We only receive the feedback you choose to send.

## Where is my data?

In the folder of each collection, as text files. The history, the cookies and the current values stay in its `.ufetch/` folder, on this computer. Secrets are in the keychain of your system.

## How do I share a collection?

With Git: push the folder to a repository your team can read. See [Git](git.md).

## Why do the scripts not run?

The collection is not approved yet. Read its scripts, then choose **Approve scripts**. In a terminal: [`ufetch collections trust`](cli/collections.md).

## A certificate is refused

The server uses an authority your system does not know. Add it in the settings, under certificates. Turning the check off hides the problem from you too: avoid it outside a test server.

## Requests fail behind a proxy

u-fetch follows the proxy of the system. Set another one in **Settings > Network and TLS**, with its exclusions.

## A secret is missing

The value is not in the keychain of this computer. Type it when u-fetch asks for it, or pass `UFETCH_VAR_<name>` in a terminal. On a Linux without a keychain, only the second way is available.

## Can I edit the files by hand?

Yes. The application shows the change at once. A [JSON Schema](format-reference.md) gives completion in your editor, and [`ufetch fmt`](cli/fmt.md) puts a file back in order.

## Will my files still open in future versions?

Yes: see the commitment in [File format](format.md#compatibility).

## Why does the web version refuse my request?

A browser only lets a page call the servers that accept it. This rule, named CORS, protects your visits; the web version cannot turn it off. [Browser limits](browser-limits.md) shows how to allow it in your own API, and three ways around it.

## Which version should I choose?

The web version to discover u-fetch or to call an API that accepts browsers. The [desktop application](../downloads.md) for everything else: it calls any server and holds every function.

## Which systems are supported?

Windows and Linux, and a [web version](web.md).
