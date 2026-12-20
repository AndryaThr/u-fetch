//! Spike QuickJS : création de contexte, chargement de chai + lodash en bytecode.

use criterion::{Criterion, criterion_group, criterion_main};
use uf_bench::spikes::js::{self, Sandbox};

fn bench(c: &mut Criterion) {
    let sandbox = Sandbox::new(64 << 20).unwrap();
    c.bench_function("js/context", |b| b.iter(|| sandbox.context().unwrap()));

    let bytecode = js::compile(&js::library_sources().unwrap()).unwrap();
    c.bench_function("js/context_with_chai_lodash", |b| {
        b.iter(|| {
            let ctx = sandbox.context().unwrap();
            ctx.with(|ctx| js::load(&ctx, &bytecode).unwrap());
        })
    });
}

criterion_group!(benches, bench);
criterion_main!(benches);
