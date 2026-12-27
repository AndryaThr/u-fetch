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

El job toma el comando de la [página de descargas](/downloads/): ajuste `UFETCH_VERSION` a la versión deseada. Los secretos pasan por `--env-var-from-env nombre=VARIABLE`, nunca en un perfil.
