# uFetch en GitHub Actions

Ejecute una colección en un job, falla si un test falla y publica el informe JUnit. El CLI es un binario estático; el job siguiente lo compila (la imagen Docker y la release llegan en los planes 69 y 70).

```yaml
name: ufetch
on: [push, pull_request]
jobs:
  api-tests:
    runs-on: ubuntu-latest
    steps:
      - uses: actions/checkout@v4
      - name: Compilar ufetch
        run: cargo build --locked --profile release-cli -p ufetch
      - uses: actions/cache@v4
        with:
          path: ~/.local/share/u-fetch
          key: ufetch-${{ hashFiles('shop/ufetch.yaml') }}
      - name: Ejecutar la colección
        run: ./target/release-cli/ufetch run ./shop -e ci --reporter-junit-export junit.xml --env-var-from-env apiKey=API_KEY
        env:
          API_KEY: ${{ secrets.API_KEY }}
      - uses: actions/upload-artifact@v4
        if: always()
        with:
          name: ufetch-report
          path: junit.xml
```

Un perfil (`ufetch run -p ci.profile.yaml`) mantiene las opciones fuera del workflow. El código de salida 1 indica una aserción fallida.
