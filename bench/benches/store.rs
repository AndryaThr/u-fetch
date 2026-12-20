//! Format de fichiers (plan 03, spike YAML) : parsing d'un fichier, ouverture de collections.

use criterion::{Criterion, criterion_group, criterion_main};
use uf_bench::data;
use uf_store::collection::load;
use uf_store::file::{self, Kind};
use uf_store::storage::FsStorage;

fn bench(c: &mut Criterion) {
    let text = data::sample_request();
    c.bench_function("store/parse_request", |b| {
        b.iter(|| file::read(Kind::Request, &text).unwrap())
    });
    let parsed = file::read(Kind::Request, &text).unwrap();
    c.bench_function("store/emit_request", |b| {
        b.iter(|| file::write(&parsed).unwrap())
    });

    let mut group = c.benchmark_group("store");
    group.sample_size(10);
    for n in [1_000, 10_000] {
        let storage = FsStorage::new(data::collection(n));
        group.bench_function(format!("load_{n}"), |b| {
            b.iter(|| {
                let c = load(&storage).unwrap();
                assert_eq!(c.entries.len(), n + 1);
            })
        });
    }
    group.finish();
}

criterion_group!(benches, bench);
criterion_main!(benches);
