# uFetch in GitLab CI

```yaml
ufetch:
  image: ghcr.io/example/ufetch:latest
  script:
    - ufetch run ./shop -e ci --reporter-junit-export junit.xml
  artifacts:
    when: always
    reports:
      junit: junit.xml
  cache:
    paths:
      - .ufetch/
```

Build the CLI image once (`docker build -f apps/cli/Dockerfile -t ufetch .`) or install the binary in the job. Pass secrets with `--env-var-from-env name=VARIABLE`, never in a profile.
