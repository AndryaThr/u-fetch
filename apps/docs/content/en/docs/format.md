---
summary: A collection is a folder of YAML files that you can read, edit and compare. Format 1 is frozen: your files will stay readable.
next: format-reference.md, git.md, cli/fmt.md
---

# File format

This page specifies version 1 of the format of a collection. The [format reference](format-reference.md) gives every field; the same definitions are published as JSON Schemas.

## Compatibility

Format 1 is frozen.

- **A format 1 file stays readable** by every later version of u-fetch.
- **Within format 1, changes only add**: a new optional field, a new value, a new type of file. A field is never removed, renamed or given another meaning.
- **Unknown fields are kept.** An older version that rewrites a file keeps the fields it does not know, at the end of their block.
- **A change that would break this gives a format 2.** A version that does not know a format opens its files read-only and says so: it never damages them.
- A later format will come with a conversion: [`ufetch migrate`](cli/migrate.md).

## Tree

```text
my-api/                          a collection
├── ufetch.yaml                  manifest
├── .gitignore                   leaves out .ufetch/ and exports/
├── collection/
│   ├── _folder.yaml             settings, variables and authentication of the collection
│   └── users/
│       ├── _folder.yaml
│       ├── get-user.req.yaml
│       ├── get-user.body.json   body larger than 64 KB
│       ├── get-user.examples/200-ok.yaml
│       └── get-user.snapshots/reference.yaml
├── environments/
│   ├── staging.yaml
│   └── staging.secrets.age      team secrets, encrypted
├── automations/*.auto.yaml
├── mocks/*.mock.yaml
├── loads/*.load.yaml
├── notes/*.note.yaml            team notes
├── scripts/lib/*.js             shared scripts
├── specs/                       OpenAPI, WSDL, GraphQL schemas
├── exports/                     results of automations, not committed
└── .ufetch/                     local state, never committed
```

The type of a file is given by its place and its extension, never by its content.

## YAML

A file is a strict subset of YAML 1.2, in UTF-8:

- A single document, whose root is a map.
- No anchor, alias, tag or duplicate key: they are errors.
- A scalar has no type of its own; the field decides. `no` is the text `no`, never `false`.

## Canonical form

u-fetch always writes a file in the same way, so that Git shows only real changes. [`ufetch fmt`](cli/fmt.md) puts any file in this form.

- Lines end with LF, the file ends with a newline, and the indentation is 2 spaces.
- Keys follow the order of the [reference](format-reference.md), never the alphabet.
- A text of several lines is a `|` block. Another text is written bare when it is safe, otherwise between double quotes.
- A default value is not written.
- Comments at the top of the file are kept. Other comments are lost when the application rewrites the file.
- A file never contains a date, a result or a state of the screen.

## Common fields

| Field    | Rule                                                                                                         |
| -------- | ------------------------------------------------------------------------------------------------------------ |
| `format` | `1`                                                                                                          |
| `id`     | A [ULID](https://github.com/ulid/spec), chosen at creation and never changed. Links use it, not the path.    |
| `name`   | The displayed name. The file name comes from it.                                                             |
| `order`  | The place among its neighbours: a text compared character by character. Without it, items follow their name. |

Moving an item changes only its own `order`: a key can always be created between two others.

## Files next to the requests

A path written in a file, such as `src: ./collection/users/avatar.png`, starts from the root of the collection. It cannot leave it.

## Secrets

A variable with `secret: true` has no `value` in the file. A program that finds one must not write it back.

`environments/<name>.secrets.age` is a YAML map of names and values, encrypted with [age](https://age-encryption.org) for the `recipients` of `ufetch.yaml`.

## Team notes

A note is one file, `notes/<ulid>.note.yaml`: two people who write at the same time get no conflict. A reply is a note with `replyTo`.

- `item` is the `id` of the item it is about; without it, the note is about the whole collection.
- `field` names one field, such as `url`, `body` or `headers[Accept]`.
- `text` is Markdown. A link to `#item:<id>` refers to an item and follows its renames.
- The author and the date are not in the file: they come from Git.

## Schemas

Each type of file has a JSON Schema, at a stable address: `https://u-fetch.herilanto.com/schemas/request.schema.json`. To have completion in an editor, start the file with:

```yaml
# yaml-language-server: $schema=https://u-fetch.herilanto.com/schemas/request.schema.json
```
