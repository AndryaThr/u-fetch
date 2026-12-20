//! Historique git (spike ADR-05) : dépôt de 100 000 commits.

use criterion::{Criterion, criterion_group, criterion_main};
use uf_bench::data;
use uf_bench::spikes::git;

fn bench(c: &mut Criterion) {
    let repo = data::git_repo(100_000);
    let mut group = c.benchmark_group("git");
    group.sample_size(10);
    group.bench_function("log_first_screen", |b| {
        b.iter(|| git::log(&repo, 50).unwrap())
    });
    group.bench_function("walk_100k", |b| {
        b.iter(|| git::count_commits(&repo).unwrap())
    });
    group.finish();
}

criterion_group!(benches, bench);
criterion_main!(benches);
