# `ufetch send`

The body goes to standard output, the status and the tests to standard error. So `ufetch send users/list | jq .` works.

A 404 or 500 status is still an answer: the command fails only if the request cannot be sent, or if a test or a script fails.

```bash
ufetch send users/list -c ./shop -e staging
ufetch send users/list -H "Accept: text/csv" -o users.csv
```

## Options

<!-- options -->

Sends one request and prints its response.

**Arguments**

- `request`: Request to send: identifier, name, path in the collection or file.

**Options**

- `-c`, `--collection <collection>`: Collection of the request: a folder or a known name. By default, the one of the current folder.
- `-e`, `--environment <environment>`: Environment to use: a name, an identifier or a file.
- `-g`, `--globals <globals>`: File of global variables.
- `--env-var <env-var>`: Sets an environment variable of the request: name=value. Repeatable.
- `--env-var-from-env <env-var-from-env>`: Sets a secret variable from a system variable: name=VARIABLE. Repeatable.
- `--global-var <global-var>`: Sets a global variable: name=value. Repeatable.
- `--timeout-request <timeout-request>`: Maximum time of a request, in milliseconds.
- `-k`, `--insecure`: Does not check the TLS certificates.
- `--trust`: Allows the scripts for this run only.
- `--persist-variables`: Saves the variables changed by the scripts.
- `--update-snapshots`: Replaces the snapshots instead of comparing them.
- `-H`, `--header <header>`: Adds or replaces a header: "Name: value". Repeatable.
- `-i`, `--include`: Prints the response headers too.
- `-o`, `--output <output>`: Writes the response body to a file.
- `--duration <duration>`: Ends a real-time session after this long (500ms, 10s, 2m).
- `--messages <messages>`: Ends a real-time session after this many received messages.

<!-- /options -->
