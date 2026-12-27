# GitHub Actions

Run a collection in a job, fail on test failures and publish the JUnit report. The command is a single static file, taken from the [downloads page](/downloads/): set `UFETCH_VERSION` to the version you want.

```yaml
name: ufetch
on: [push, pull_request]
jobs:
  api-tests:
    runs-on: ubuntu-latest
    env:
      UFETCH_VERSION: 0.1.0
    steps:
      - uses: actions/checkout@v4
      - name: Install ufetch
        run: curl -fsSL "https://u-fetch.herilanto.com/downloads/$UFETCH_VERSION/ufetch-cli-$UFETCH_VERSION-linux-x64-musl.tar.gz" | tar -xzf -
      - name: Cache the local database
        uses: actions/cache@v4
        with:
          path: ~/.local/share/u-fetch
          key: ufetch-${{ hashFiles('shop/ufetch.yaml') }}
      - name: Run the collection
        run: ./ufetch run ./shop -e ci --reporter-junit-export junit.xml --env-var-from-env apiKey=API_KEY
        env:
          API_KEY: ${{ secrets.API_KEY }}
      - uses: actions/upload-artifact@v4
        if: always()
        with:
          name: ufetch-report
          path: junit.xml
```

A profile (`ufetch run -p ci.profile.yaml`) keeps the options out of the workflow. JUnit reports are read by GitHub's test summary; exit code 1 means an assertion failed.
