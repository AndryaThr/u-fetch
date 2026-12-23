# `ufetch secrets`

A value is never shown and never given as an argument, where other programs could read it. Without `--from-env`, it is read from standard input.

`ufetch secrets edit <env>` decrypts the environment’s team secrets into a private temporary file and opens it in `$VISUAL` / `$EDITOR` (or the system editor). The file is deleted when the editor returns; its contents are neither displayed nor logged. Delete an entry to remove that secret; an empty file removes the encrypted file. Only variables declared `secret: true` in the environment are accepted, with a non-empty value.

For scripts and CI, the `UFETCH_AGE_IDENTITY` variable (an `AGE-SECRET-KEY-1…` identity) takes precedence over the keyring age identity.

```bash
ufetch secrets list -c ./shop
ufetch secrets set apiKey -c ./shop -e staging --from-env API_KEY
ufetch secrets edit staging -c ./shop
```

## Options

<!-- options -->

### `ufetch secrets list`

Lists the secret variables and whether they have a value.

**Options**

- `-c`, `--collection <collection>`: Collection: a folder or a known name. [.]
- `-e`, `--environment <environment>`: Name or identifier of the environment. By default, all of them.

### `ufetch secrets set`

Stores a secret value, read from standard input.

**Arguments**

- `name`: Name of the secret variable.

**Options**

- `-c`, `--collection <collection>`: Collection: a folder or a known name. [.]
- `-e`, `--environment <environment>`: Name or identifier of the environment. By default, the active one.
- `--from-env <from-env>`: Reads the value from this system variable.
- `--team`: Uses the encrypted file shared with the team.

### `ufetch secrets delete`

Deletes a secret value.

**Arguments**

- `name`: Name of the secret variable.

**Options**

- `-c`, `--collection <collection>`: Collection: a folder or a known name. [.]
- `-e`, `--environment <environment>`: Name or identifier of the environment. By default, the active one.
- `--team`: Uses the encrypted file shared with the team.

### `ufetch secrets edit`

Edits an environment’s team secrets in your editor.

**Arguments**

- `environment`: Environment whose team secrets to edit.

**Options**

- `-c`, `--collection <collection>`: Collection: a folder or a known name. [.]

### `ufetch secrets recipients list`

Prints your public key and the recipients.

**Options**

- `-c`, `--collection <collection>`: Collection: a folder or a known name. [.]

### `ufetch secrets recipients add`

Adds a recipient and encrypts the team secrets again.

**Arguments**

- `name`: Name of the person.
- `public-key`: Public key of the person, which starts with age1.

**Options**

- `-c`, `--collection <collection>`: Collection: a folder or a known name. [.]

### `ufetch secrets recipients remove`

Removes a recipient and encrypts the team secrets again.

**Arguments**

- `public-key`: Public key of the person, which starts with age1.

**Options**

- `-c`, `--collection <collection>`: Collection: a folder or a known name. [.]

<!-- /options -->
