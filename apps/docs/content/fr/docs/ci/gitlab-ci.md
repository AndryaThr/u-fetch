# uFetch dans GitLab CI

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

Construisez l’image du CLI une fois (`docker build -f apps/cli/Dockerfile -t ufetch .`) ou installez le binaire dans le job. Les secrets passent par `--env-var-from-env nom=VARIABLE`, jamais dans un profil.
