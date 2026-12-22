# `ufetch fmt`

Sorts the keys and aligns the files, as the application does when it saves. `--check` suits a CI job or a git hook.

```bash
ufetch fmt ./shop
ufetch fmt ./shop --check
```

## Options

<!-- options -->

Rewrites the files of a collection in their standard form.

**Arguments**

- `target`: Collection, folder or file: a path or a known name. [.]

**Options**

- `--check`: Changes nothing and fails if a file is not in its standard form.

<!-- /options -->
