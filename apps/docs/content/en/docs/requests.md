---
summary: Write a request, send it, and read the response in its own format. Large responses go to disk, and every send stays in the history.
next: variables.md, authentication.md, scripts.md
---

# Requests and responses

## Write a request

A request has a method, an address and tabs for its parameters, headers, body, authentication, scripts, tests and settings.

- **Path parameters**: write `/users/:id`, then fill in `id` in the parameters.
- **Disabled lines**: clear the box in front of a line to keep it in the file without sending it.
- **Body**: JSON, XML, text, HTML, JavaScript, form, URL-encoded or a file. A text body larger than 64 KB is stored in its own file, next to the request.
- **Settings**: timeout, redirects, HTTP version, proxy or TLS for this request only.

What a request does not say comes from its folder, then from the collection, then from your settings. The authentication tab shows where the value in use comes from.

## Send it

`Ctrl+Enter` sends the request. **Cancel** stops it and closes the connection at once.

**Code as…** gives the same request for cURL and for the usual languages and libraries.

## Read the response

- **Body**: formatted text, tree, table, preview, hexadecimal. Bodies of several hundred megabytes open without filling the memory.
- **Filter**: a JSONPath expression such as `$.items[*].name`, or an XPath expression for XML.
- **Timings**: name resolution, connection, TLS, waiting and download.
- **Tests**: the result of your assertions and scripts.

An HTML preview never runs the scripts of the page unless you allow it in the settings. A page built by its scripts may therefore stay incomplete there: **Open in the browser** shows all of it.

The images, styles and fonts of the page are loaded only when you ask, with **Load** or, for a chosen site, **Always**. u-fetch requests them with the proxy and the certificates of the request, with neither cookies nor authentication. A public page cannot make u-fetch reach an address of your computer or of your network. The **Inspection** tab lists these requests, including those that failed.

## Download a large file

As soon as the announced size of a response exceeds 100 MB, or the amount received goes past that threshold, u-fetch stops and asks what to do: **Save to a file**, **Receive anyway** or **Cancel**. The threshold is in the response settings; 0 turns the question off. The command line tool, automations and load tests never ask.

**Send and save to a file**, in the menu next to **Send**, writes the response straight to the file you choose, without keeping it in memory. Scripts and tests then run without the response body, as they do beyond 32 MB.

The default timeout of 30 seconds does not cut a file that is still arriving: after the headers, only the time without any data counts. A timeout you choose covers the whole request.

A cancelled or interrupted response stays readable, marked incomplete. **Resume** asks for the rest if the server allows it; if the server sends everything again, u-fetch tells you.

Text sent in pieces is shown while it arrives. For an endless stream, **Cancel** keeps what has already arrived.

## Keep and compare

- **Examples** are saved responses. They document the request and feed the [mock server](mock.md).
- **Snapshots** freeze a reference response; later responses are compared with it, with ignored fields and tolerances.
- **History** keeps what you sent, on this computer only. Secret values are masked unless you ask otherwise.

## Check without a script

The tests tab checks the status, the headers, the time and the JSON Schema of the response:

```yaml
expect:
  status: [200, 201]
  headers: { Content-Type: application/json }
  maxTimeMs: 500
```

The menu of a value in the response turns it into an assertion.
