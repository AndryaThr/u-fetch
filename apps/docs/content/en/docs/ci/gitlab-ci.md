# GitLab CI

```yaml
ufetch:
  image: alpine:3
  variables:
    UFETCH_VERSION: "0.1.0"
  before_script:
    - wget -qO- "https://u-fetch.herilanto.com/downloads/$UFETCH_VERSION/ufetch-cli-$UFETCH_VERSION-linux-x64-musl.tar.gz" | tar -xzf -
  script:
    - ./ufetch run ./shop -e ci --reporter-junit-export junit.xml
  artifacts:
    when: always
    reports:
      junit: junit.xml
  cache:
    paths:
      - .ufetch/
```

The job takes the command from the [downloads page](/downloads/): set `UFETCH_VERSION` to the version you want. Pass secrets with `--env-var-from-env name=VARIABLE`, never in a profile.
