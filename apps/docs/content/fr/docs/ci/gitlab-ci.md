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

Le job prend la commande sur la [page de téléchargement](/downloads/) : réglez `UFETCH_VERSION` sur la version voulue. Les secrets passent par `--env-var-from-env nom=VARIABLE`, jamais dans un profil.
