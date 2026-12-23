# Command line

`ufetch` runs without the application, for example in a CI job. It reads the same collections and gives the same results.

```bash
ufetch run ./shop -e staging
```

## Profiles

A profile holds the options of a command, in YAML or JSON. Its keys are the long names of the options.

```yaml
# ci.profile.yaml
$schema: ./profile.schema.json
command: run
target: ./shop
environment: staging
iterations: 3
delay-request: 500
reporters: [cli, junit]
reporter-junit-export: out/junit.xml
bail: true
```

```bash
ufetch run -p ci.profile.yaml
ufetch -p ci.profile.yaml                     # the profile gives the command
ufetch run -p ci.profile.yaml --iterations 1  # the command line wins
```

A repeatable option takes a list. An option such as `--env-var` takes an object. Paths start from the folder of the profile.

The strongest value wins, in this order: the command line, a variable such as `UFETCH_ITERATIONS`, the `-p` profiles from last to first, your default profile, then the settings of the application.

A profile never contains a secret. Give the name of a system variable instead: `env-var-from-env: { apiKey: API_KEY }`.

## Exit codes

- `0`: success.
- `1`: a request, a test or the command failed.
- `2`: an option or a profile is not valid. Nothing was sent.
- `130`: stopped with Ctrl+C.

## Git merge

The app can declare `ufetch` as the merge driver of a repository (Git tool, “Install the merge driver”). `git merge` then merges collection files field by field: only a field changed on both sides is a conflict.

The `.gitattributes` file is committed with the collection, but Git never shares the command itself. Declare it once in each clone, for example in a CI job:

```bash
git config merge.ufetch.driver "ufetch merge-driver %O %A %B %P"
git merge feature
```

## Common options

<!-- options -->

- `-p`, `--profile <profile>`: Reads options from a profile: a file, or the name of one of your profiles. Repeatable, the last one wins.
- `--lang <en|fr|es>`: Language of the messages.
- `--output-format <human|json|jsonl>`: Format of the result: text, one JSON document, or one JSON object per line. [human]
- `--no-color`: Prints without colors.
- `-q`, `--quiet`: Prints only the result and the failures.
- `-v`, `--verbose`: Prints more details.
- `-h`, `--help`: Prints this help.
- `-V`, `--version`: Prints the version.

<!-- /options -->
