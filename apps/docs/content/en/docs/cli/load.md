# `ufetch load`

Sends the same request, or a whole scenario, with several virtual users, then gives the rate, the error rate and the latencies.

```bash
ufetch load collection/users/list.req.yaml --vus 50 --duration 30s
ufetch load https://api.example.com/health --rate 200 --duration 1m
ufetch load loads/peak.load.yaml --reporter-html-export out/peak.html
```

The target is a request, a folder (its HTTP requests in order), an automation, a WebSocket or SSE request, a `*.load.yaml` file or a URL.

## Pace

- `--vus`: each virtual user repeats the scenario and waits for its response before going on.
- `--rate`: requests start at this rate, even when responses are late. `--vus` is then the highest number of scenarios in progress; a start with no free user is dropped and counted.
- `--stage`: the target changes steadily over the stage. `--stage 30s:50 --stage 1m:50 --stage 10s:0` climbs to 50, holds for one minute, then goes down.

Without `--duration`, `--iterations` or `--stage`, the test lasts 10 seconds.

## Success and failure

A response is a failure when one of its tests fails. Without a test, a status of 400 or more is a failure. The command exits with code 1 when a limit is crossed; without `--max-error-rate`, no failure is accepted.

## Compare two versions

```bash
ufetch load loads/peak.load.yaml --label main --reporter-json-export main.json
ufetch load loads/peak.load.yaml --label feature --compare main.json --tolerance 15
```

A latency that rises or a rate that drops beyond the tolerance makes the command fail. To compare two existing reports without sending anything: `ufetch load feature.json --compare main.json`.

## k6 export

`--export-k6 script.js` writes a [k6](https://k6.io) script that sends the same requests at the same pace. Secrets are left out: the script reads them from variables listed at its top. Scripts, tests and generated values are not carried over.

## Options

<!-- options -->

Runs a load test on a request, a folder, an automation or a URL.

**Arguments**

- `target`: Request, folder, automation, *.load.yaml file or URL. A JSON report is read again without sending anything.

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
- `-u`, `--vus <vus>`: Virtual users working at the same time.
- `-d`, `--duration <duration>`: How long to run: 30s, 5m, 1h.
- `-n`, `--iterations <iterations>`: Number of full passes of the scenario, shared by the virtual users.
- `-r`, `--rate <rate>`: Requests per second to start, whatever the response times are.
- `-s`, `--stage <stage>`: Ramp stage, as duration:target (30s:50). Repeat it to chain stages. The target is a number of virtual users, or a rate with --rate.
- `--threads <threads>`: Sending threads. By default, one per core.
- `--max-error-rate <max-error-rate>`: Highest error rate accepted, in percent. 0 by default.
- `--max-p50 <max-p50>`: Highest p50 latency accepted, in milliseconds.
- `--max-p90 <max-p90>`: Highest p90 latency accepted, in milliseconds.
- `--max-p99 <max-p99>`: Highest p99 latency accepted, in milliseconds.
- `--min-rps <min-rps>`: Lowest rate accepted, in requests per second.
- `--label <label>`: Name of the measured version (branch, tag…), kept in the report.
- `--reporter-json-export <reporter-json-export>`: File to write the JSON report to.
- `--reporter-html-export <reporter-html-export>`: File to write the HTML report to.
- `--compare <compare>`: JSON report to compare the result with. A regression makes the command fail.
- `--tolerance <tolerance>`: Change accepted when comparing, in percent. [10]
- `--export-k6 <export-k6>`: Writes the test as a k6 script to this file, and sends nothing.

<!-- /options -->
