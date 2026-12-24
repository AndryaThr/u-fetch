# {{project-name}}

Plugin u-fetch de type `{{kind}}`.

```sh
rustup target add wasm32-wasip2
cargo build --release --target wasm32-wasip2
cp target/wasm32-wasip2/release/*.wasm plugin.wasm
ufetch plugins install .
```
