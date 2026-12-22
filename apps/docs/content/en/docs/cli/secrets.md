# `ufetch secrets`

A value is never shown and never given as an argument, where other programs could read it. Without `--from-env`, it is read from standard input.

```bash
ufetch secrets list -c ./shop
ufetch secrets set apiKey -c ./shop -e staging --from-env API_KEY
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
