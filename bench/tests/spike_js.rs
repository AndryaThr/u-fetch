//! Spike QuickJS (plan 02) : bibliothèques en bytecode, timeout, limite mémoire.

use std::time::{Duration, Instant};

use rquickjs::{CatchResultExt, Context};
use uf_bench::spikes::js::{self, Sandbox};

#[test]
fn chai_and_lodash_run_from_bytecode_in_a_fresh_context() {
    let sources = js::library_sources().expect("yarn install (chai, lodash dans node_modules)");
    let bytecode = js::compile(&sources).unwrap();
    let sandbox = Sandbox::new(64 << 20).unwrap();
    for _ in 0..2 {
        let ctx: Context = sandbox.context().unwrap();
        ctx.with(|ctx| {
            js::load(&ctx, &bytecode).unwrap();
            let sum: i32 = ctx.eval("lodash.sum([1, 2, 3])").unwrap();
            assert_eq!(sum, 6);
            let ok: bool = ctx
                .eval("chai.expect({ a: 1 }).to.deep.equal({ a: 1 }); true")
                .unwrap();
            assert!(ok);
            let failed = ctx.eval::<(), _>("chai.expect(1).to.equal(2)").catch(&ctx);
            assert!(failed.is_err(), "une assertion chai échoue bien");
            // Contexte neuf : rien ne fuit d'une exécution à l'autre.
            let leaked: bool = ctx.eval("typeof globalThis.leak !== 'undefined'").unwrap();
            assert!(!leaked);
            ctx.eval::<(), _>("globalThis.leak = 1").unwrap();
        });
    }
}

#[test]
fn infinite_loops_are_interrupted() {
    let sandbox = Sandbox::new(64 << 20).unwrap();
    let ctx = sandbox.context().unwrap();
    let start = Instant::now();
    let result = sandbox.run(Duration::from_millis(100), || {
        ctx.with(|ctx| ctx.eval::<(), _>("while (true) {}").catch(&ctx).is_err())
    });
    assert!(result, "la boucle est interrompue");
    assert!(start.elapsed() < Duration::from_secs(2));
}

#[test]
fn memory_limit_is_enforced() {
    let sandbox = Sandbox::new(16 << 20).unwrap();
    let ctx = sandbox.context().unwrap();
    let failed = ctx.with(|ctx| {
        ctx.eval::<(), _>("const a = []; for (;;) a.push('x'.repeat(1024) + a.length);")
            .catch(&ctx)
            .is_err()
    });
    assert!(failed, "l'allocation dépasse la limite");
}
