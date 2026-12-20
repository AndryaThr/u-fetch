//! Portées de variables, résolution et templating `{{ }}` (plan 14).
//!
//! Crate **portable**, sans E/S : les portées sont construites par l'appelant
//! (paramètres, fichiers de collection, base globale, trousseau…).

pub mod dynamic;
pub mod resolver;

pub use resolver::{
    CI_PREFIX, MAX_DEPTH, Rendered, Resolved, Resolver, Scope, ScopeKind, Span, Value, VarRef,
    ci_scope, cli_scope, token_names,
};
