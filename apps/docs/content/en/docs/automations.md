---
summary: Chain requests, conditions, loops and files in a drawing. The result is a text file that also runs in a terminal or on a schedule.
badge: desktop
next: scripts.md, cli/schedule.md, load.md
---

# Automations

An automation runs requests in order and passes values from one to the next: log in, read every page of a list, write the result to a file. It is a file, `automations/<name>.auto.yaml`, that you edit in the application or by hand.

```yaml
format: 1
id: 01JFR0AB12CD34EF56GH78JK90
name: Product export
steps:
  - id: login
    request: 01JFQ5LOGIN000000000000000
    extract:
      token: { from: body, path: $.access_token, secret: true }
  - id: products
    request: 01JFQ5PRODUCTS0000000000000
    with:
      authToken: "{{steps.login.token}}"
    paginate:
      {
        type: page,
        param: page,
        stopWhen: "{{ empty(steps.products.body.$.items) }}",
        maxPages: 500,
      }
    collect: $.items[*]
    reauth: { onStatus: [401], rerun: login }
outputs:
  - from: steps.products.collected
    file: exports/products.csv
    format: csv
```

## Steps

A step refers to a request of the collection (`request`, with `override` to change a part of it), contains its own request (`http`, `graphql`, `soap`, `ws`, `sse`, `sio`, `grpc`, `mqtt`, `mcp`), or groups other steps (`group`, `branch`, `parallel`).

## Pass a value

`extract` reads a value from the body (JSONPath or XPath), a header, a cookie, the status, a regular expression or a script. It is then available as `{{steps.<step>.<value>}}`. Also available: `{{steps.<step>.status}}`, `.durationMs`, `.headers.<Name>` and `.body`.

A value marked `secret` is masked in reports, logs and history.

## Repeat

- `loop.forEach` goes through a list, or the lines of a CSV or JSON file. `times`, `while` and `until` are the other forms.
- `paginate` follows the pages of a list: `page`, `offset`, `cursor`, `link-header`, `next-url` or `relay` for GraphQL.
- `collect` gathers the items of every page.

## Time and failures

- `delayMs`, `delayBeforeMs` and `rateLimit` slow the run down.
- `timeoutMs` stops a request that takes too long.
- `retry` tries again after a status such as 429 or 503, and waits longer each time.
- `onError: continue` goes on after a failed step. By default, the run stops.

## Conditions

`if`, `while`, `until`, `breakWhen` and `stopWhen` take an expression between `{{ }}`: comparisons, `&&`, `||`, `!`, `len()`, `contains()` and `empty()`.

## Run it

In the application, the timeline shows each step as it runs, and you can start again from any step. On the command line:

```bash
ufetch run ./shop/automations/export.auto.yaml -e staging --input pageSize=50
```

See [`ufetch run`](cli/run.md) and [`ufetch schedule`](cli/schedule.md) to run it at a fixed time. Every field is in the [format reference](format-reference.md#automations-auto-yaml).
