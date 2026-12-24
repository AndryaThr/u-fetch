# uFetch in GitHub Actions

Run a collection in a job, fail on test failures and publish the JUnit report. The CLI is a single static binary; the job below builds it once (the Docker image and published release arrive with plans 70 and 69).

```yaml
name: ufetch
on: [push, pull_request]
jobs:
  api-tests:
    runs-on: ubuntu-latest
    steps:
      - uses: actions/checkout@v4
      - name: Build ufetch
        run: cargo build --locked --profile release-cli -p ufetch
      - name: Cache the local database
        uses: actions/cache@v4
        with:
          path: ~/.local/share/u-fetch
          key: ufetch-${{ hashFiles('shop/ufetch.yaml') }}
      - name: Run the collection
        run: ./target/release-cli/ufetch run ./shop -e ci --reporter-junit-export junit.xml --env-var-from-env apiKey=API_KEY
        env:
          API_KEY: ${{ secrets.API_KEY }}
      - uses: actions/upload-artifact@v4
        if: always()
        with:
          name: ufetch-report
          path: junit.xml
```

A profile (`ufetch run -p ci.profile.yaml`) keeps the options out of the workflow. JUnit reports are read by GitHub's test summary; exit code 1 means an assertion failed.
