//! Gros bodies (ADR-08) : index de lignes d'un JSON de 500 Mo, lecture d'une fenêtre.

use criterion::{Criterion, criterion_group, criterion_main};
use uf_bench::data;
use uf_core::body::LineIndex;

fn bench(c: &mut Criterion) {
    let path = data::large_json(500);
    let mut group = c.benchmark_group("body");
    group.sample_size(10);
    group.bench_function("index_500mb", |b| {
        b.iter(|| LineIndex::build(&path).unwrap())
    });
    let index = LineIndex::build(&path).unwrap();
    let middle = index.lines() / 2;
    group.bench_function("read_window", |b| {
        b.iter(|| index.read(middle, 256).unwrap())
    });
    group.finish();
}

criterion_group!(benches, bench);
criterion_main!(benches);
