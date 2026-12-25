//! Moteur de charge (plan 62) : utilisateurs virtuels sur plusieurs `Multi`
//! libcurl, latences HDR agrégées par thread, connexions temps réel, comparaison
//! de rapports, sorties HTML et k6.
//!
//! La crate ne connaît pas les collections : `uf-core` lui fournit un scénario.

pub mod campaign;
pub mod html;
pub mod http;
pub mod k6;
mod plan;
pub mod realtime;
pub mod report;

pub use campaign::{Campaign, Worker};
pub use plan::Plan;
pub use report::{
    Breach, ComparisonRow, Latency, LoadBatch, LoadComparison, LoadReport, LoadSample,
    RealtimeReport, RequestReport,
};
