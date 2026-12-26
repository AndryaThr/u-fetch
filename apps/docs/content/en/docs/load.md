---
summary: Send your requests with many virtual users and read throughput, failures and latencies. Only test servers that belong to you.
badge: desktop
next: cli/load.md, automations.md
---

# Load tests

A load test sends your requests with several virtual users and measures what the server can take: rate, failures and latencies.

Only test a server you are in charge of. A test can slow it down or stop it.

## Run a test

1. Open a collection, then the **Load test** tool.
2. In **What to send**, choose a request, a folder, an automation or the whole collection.
3. Choose the pace:
   - **Virtual users in a loop**: each one repeats the scenario and waits for its responses. Use it to know how many people the server accepts at once.
   - **Fixed rate**: requests start at the requested rate, even when the server slows down. Use it to check a target in requests per second.
4. Choose a duration, a number of passes or stages, then **Start**.

The charts move forward during the test. A running test changes neither the history nor the variables of the collection.

## What is sent

Requests are sent as they are from their tab: active environment, authentication, scripts and tests included. Each virtual user keeps its own variables and its own connections.

A request without a script or a generated value is prepared only once per second. Scripts make each request heavier: to measure the highest rate of a server, prefer a request without a script.

With a WebSocket request, each virtual user opens a connection, sends a message and measures the time to its acknowledgement. With an SSE request, it opens the connection and counts the messages received.

## Read the result

- **p50**, **p90**, **p99**: half, 90% and 99% of the responses arrived within this time.
- **Error rate**: responses with a failed test, or with a status of 400 or more when there is no test, and requests without a response.
- **Dropped starts**: with a fixed rate, every virtual user was busy. Raise their number.

Limits turn these measures into a success or a failure. Without a limit, any failure makes the test fail.

## Compare two versions

Write the name of the version in **Measured version** before each test. Then open the recent report and choose the old one in **Compare with**. A change of more than 10% in the wrong direction is reported as a regression.

Compare tests made on the same computer, with the same settings.

## Share and automate

**Save the test** writes a file in the `loads` folder of the collection, to be shared with it:

```yaml
format: 1
id: PEAK
name: Peak hour
scenario: collection/users
vus: 1
stages:
  - durationSecs: 30
    target: 50
  - durationSecs: 60
    target: 50
thresholds:
  maxErrorRate: 0.01
  maxP99Ms: 300
```

Run this file in a CI job with [`ufetch load`](cli/load.md). A report is exported as HTML or JSON, and a test of HTTP requests as a k6 script.
