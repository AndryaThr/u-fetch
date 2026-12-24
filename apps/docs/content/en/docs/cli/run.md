# `ufetch run`

The scripts of a collection run only if you allowed them, in the application or with `ufetch collections trust`. In a CI job, use `--trust`.

A Postman collection runs directly, without being converted. After Ctrl+C, `--resume` continues an automation where it stopped.

```bash
ufetch run ./shop -e staging --reporters cli,junit
ufetch run ./shop/collection/users -d users.csv
ufetch run ./shop/automations/export.auto.yaml --output users.csv
ufetch run catalog.postman_collection.json -e staging.postman_environment.json
```

## Options

<!-- options -->

Runs a collection, a folder, a request, an automation or a Postman file.

**Arguments**

- `target`: Collection, folder or file: a path or a known name. [.]

**Options**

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
- `-n`, `--iterations <iterations>`: Number of iterations. By default, one per line of data.
- `-d`, `--iteration-data <iteration-data>`: CSV or JSON file with the data of each iteration.
- `--delay-request <delay-request>`: Pause between two requests, in milliseconds. [0]
- `--bail`: Stops at the first failure.
- `-r`, `--reporters <cli|json|junit|html>`: Reports to produce, separated by commas. [cli]
- `--reporter-json-export <reporter-json-export>`: File of the JSON report.
- `--reporter-junit-export <reporter-junit-export>`: File of the JUnit report.
- `--reporter-html-export <reporter-html-export>`: File of the HTML report.
- `--report-dir <report-dir>`: Directory where timestamped reports are written.
- `--export-environment <export-environment>`: Writes the environment after the run to a Postman file, without secret values.
- `--input <input>`: Input of the automation: name=value. Repeatable.
- `--input-from-env <input-from-env>`: Input of the automation read from a system variable: name=VARIABLE. Repeatable.
- `--from-step <from-step>`: Starts the automation at this step.
- `--resume`: Continues the last interrupted run of the automation.
- `-o`, `--output <output>`: File written by the automation, instead of the one it defines.
- `--watch`: Re-runs the target whenever a watched file changes or at a fixed interval.
- `--watch-path <watch-path>`: Extra external folder or file to watch besides the collection. Repeatable.
- `--interval <interval>`: Watch mode rerun interval: 500ms, 10s, 2m…

<!-- /options -->
