# uFetch en GitLab CI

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

Construya la imagen del CLI una vez (`docker build -f apps/cli/Dockerfile -t ufetch .`) o instale el binario en el job. Los secretos pasan por `--env-var-from-env nombre=VARIABLE`, nunca en un perfil.
