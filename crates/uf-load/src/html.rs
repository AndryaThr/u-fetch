//! Rapport HTML autonome : ni script, ni ressource externe.

use uf_runner::report::Words;

use crate::report::{Latency, LoadReport, RequestReport, failure, measure};

const STYLE: &str = "\
:root{color-scheme:light dark;font:15px/1.5 system-ui,sans-serif}\
body{max-width:1080px;margin:2rem auto;padding:0 1rem}\
table{border-collapse:collapse;width:100%;font-variant-numeric:tabular-nums}\
th,td{padding:.35rem .6rem;border-bottom:1px solid #8884;text-align:right}\
th:first-child,td:first-child{text-align:left}\
dl{display:grid;grid-template-columns:repeat(auto-fit,minmax(9rem,1fr));gap:.75rem}\
dl div{border:1px solid #8884;border-radius:.5rem;padding:.6rem .8rem}\
dt{opacity:.7;font-size:.85rem}dd{margin:0;font-size:1.25rem}\
svg{width:100%;height:auto}polyline{fill:none;stroke-width:2;vector-effect:non-scaling-stroke}\
.rps{stroke:#2a78d6}.p99{stroke:#c2570c}.bad{color:#c62828}";

fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// Courbe d'une mesure sur toute la campagne, avec sa plus grande valeur.
fn curve(points: &[(f64, f64)], class: &str, label: &str, unit: &str) -> String {
    let end = points.last().map_or(1.0, |(at, _)| at.max(1.0));
    let top = points
        .iter()
        .fold(0.0_f64, |top, (_, value)| top.max(*value));
    let line: String = points
        .iter()
        .map(|(at, value)| {
            let y = 100.0 - value / top.max(f64::MIN_POSITIVE) * 100.0;
            format!("{:.1},{y:.1} ", at / end * 1_000.0)
        })
        .collect();
    format!(
        "<h3>{label} — max {}</h3>\
         <svg viewBox=\"0 -2 1000 104\" preserveAspectRatio=\"none\" height=\"120\" role=\"img\" aria-label=\"{label}\">\
         <polyline class=\"{class}\" points=\"{}\"/></svg>\n",
        measure(unit, top),
        line.trim_end()
    )
}

fn row(name: &str, report: &RequestReport) -> String {
    let Latency {
        p50, p90, p99, max, ..
    } = report.latency;
    format!(
        "<tr><td>{}</td><td>{:.0}</td><td>{:.0}</td><td>{:.1}</td><td>{p50:.2}</td><td>{p90:.2}</td><td>{p99:.2}</td><td>{max:.2}</td></tr>\n",
        escape(name),
        report.requests,
        report.errors,
        report.rps,
    )
}

/// Rapport dans la langue de `words` (`locales/*/load.ftl`).
pub fn html(report: &LoadReport, words: &dyn Words) -> String {
    let word = |id: &str| escape(&words.text(id, &[]));
    let name = escape(&report.name);
    let mut out = format!(
        "<!doctype html>\n<html lang=\"{}\"><head><meta charset=\"utf-8\">\
         <meta name=\"viewport\" content=\"width=device-width\"><title>{name}</title><style>{STYLE}</style></head>\n\
         <body><h1>{name}</h1><p>{}{}</p>\n",
        word("report-lang"),
        escape(&report.scenario),
        report
            .label
            .as_ref()
            .map(|label| format!(" · {}", escape(label)))
            .unwrap_or_default(),
    );
    if report.stopped {
        out.push_str(&format!("<p class=\"bad\">{}</p>\n", word("load-stopped")));
    }
    for breach in &report.breaches {
        out.push_str(&format!(
            "<p class=\"bad\">{} : {} ({} {})</p>\n",
            word(&format!("load-metric-{}", breach.metric)),
            measure(&breach.metric, breach.value),
            word("load-limit"),
            measure(&breach.metric, breach.limit),
        ));
    }
    let latency = &report.total.latency;
    let mut tiles = vec![
        (
            "load-metric-requests",
            format!("{:.0}", report.total.requests),
        ),
        ("load-metric-rps", measure("rps", report.total.rps)),
        (
            "load-metric-errorRate",
            measure("errorRate", report.error_rate()),
        ),
        ("load-metric-p50", measure("p50", latency.p50)),
        ("load-metric-p90", measure("p90", latency.p90)),
        ("load-metric-p99", measure("p99", latency.p99)),
        ("load-metric-max", measure("max", latency.max)),
        (
            "load-metric-duration",
            format!("{:.1} s", report.duration / 1_000.0),
        ),
        ("load-metric-vus", report.vus.to_string()),
    ];
    if report.dropped > 0.0 {
        tiles.push(("load-metric-dropped", format!("{:.0}", report.dropped)));
    }
    if let Some(realtime) = &report.realtime {
        tiles.extend([
            (
                "load-metric-connections",
                format!("{:.0}", realtime.connections),
            ),
            (
                "load-metric-messages",
                measure("rps", realtime.message_rate),
            ),
            (
                "load-metric-disconnections",
                measure("errorRate", realtime.disconnection_rate),
            ),
        ]);
    }
    out.push_str("<dl>");
    for (id, value) in tiles {
        out.push_str(&format!("<div><dt>{}</dt><dd>{value}</dd></div>", word(id)));
    }
    out.push_str("</dl>\n");
    if report.timeline.len() > 1 {
        let points = |value: fn(&crate::LoadSample) -> f64| -> Vec<(f64, f64)> {
            report.timeline.iter().map(|s| (s.at, value(s))).collect()
        };
        out.push_str(&curve(
            &points(|s| s.rps),
            "rps",
            &word("load-metric-rps"),
            "rps",
        ));
        out.push_str(&curve(
            &points(|s| s.p99),
            "p99",
            &word("load-metric-p99"),
            "p99",
        ));
    }
    let heads: String = [
        "load-request",
        "load-metric-requests",
        "load-metric-errors",
        "load-metric-rps",
        "load-metric-p50",
        "load-metric-p90",
        "load-metric-p99",
        "load-metric-max",
    ]
    .iter()
    .map(|id| format!("<th>{}</th>", word(id)))
    .collect();
    out.push_str(&format!("<table><thead><tr>{heads}</tr></thead><tbody>\n"));
    for request in &report.requests {
        out.push_str(&row(&request.name, request));
    }
    out.push_str("</tbody></table>\n");
    if !report.failures.is_empty() {
        out.push_str(&format!(
            "<h2>{}</h2><table><tbody>\n",
            word("load-failures")
        ));
        for (kind, count) in &report.failures {
            out.push_str(&format!(
                "<tr><td>{}</td><td>{count:.0}</td></tr>\n",
                escape(&failure(kind, words))
            ));
        }
        out.push_str("</tbody></table>\n");
    }
    out.push_str("</body></html>\n");
    out
}
