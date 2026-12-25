//! Rapports d'un `RunReport` : CLI, JSON, JUnit XML et HTML autonome.
//!
//! Les libellés viennent de l'hôte ([`Words`]) : la crate n'a pas de textes.

use uf_model::CoreError;

use crate::{ItemResult, RunReport, RunSummary, RunnerTest};

/// Textes d'un rapport, dans la langue de l'utilisateur.
pub trait Words {
    /// Libellé `id` (`locales/*/report.ftl`).
    fn text(&self, id: &str, args: &[(&str, u32)]) -> String;
    fn error(&self, error: &CoreError) -> String;
}

fn xml_escape(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for ch in value.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            // Interdits en XML 1.0, même échappés : le fichier serait illisible.
            ch if ch < ' ' && !matches!(ch, '\n' | '\r' | '\t') => out.push('\u{fffd}'),
            ch => out.push(ch),
        }
    }
    out
}

/// Statut et durée d'une réponse : `200 · 12 ms`.
fn response(result: &ItemResult) -> Option<String> {
    let parts: Vec<String> = [
        result.status.map(|status| status.to_string()),
        result.duration_ms.map(|ms| format!("{ms:.0} ms")),
    ]
    .into_iter()
    .flatten()
    .collect();
    (!parts.is_empty()).then(|| parts.join(" · "))
}

/// Lignes d'un résultat : la requête, ses tests, son erreur.
pub fn cli_result(result: &ItemResult, words: &dyn Words) -> String {
    let mark = if result.skipped {
        "-"
    } else if result.passed() {
        "✓"
    } else {
        "✗"
    };
    let mut out = format!("{mark} [{}] {}", result.iteration + 1, result.name);
    if result.id != result.name {
        out.push_str(&format!(" ({})", result.id));
    }
    if let Some(response) = response(result) {
        out.push_str(&format!(" {response}"));
    }
    out.push('\n');
    for test in &result.tests {
        let mark = if test.skipped {
            "-"
        } else if test.passed {
            "✓"
        } else {
            "✗"
        };
        out.push_str(&format!("    {mark} {}", test.name));
        if let Some(error) = &test.error {
            out.push_str(&format!(" — {error}"));
        }
        out.push('\n');
    }
    if let Some(error) = &result.error {
        out.push_str(&format!("    {}\n", words.error(error)));
    }
    out
}

pub fn cli_summary(summary: &RunSummary, words: &dyn Words) -> String {
    words.text(
        "report-summary",
        &[
            ("requests", summary.requests),
            ("passed", summary.passed),
            ("failed", summary.failed),
            ("skipped", summary.skipped),
            ("tests", summary.tests),
            ("failedTests", summary.failed_tests),
        ],
    )
}

/// Sortie lisible (une ligne par requête + bilan).
pub fn cli(report: &RunReport, words: &dyn Words) -> String {
    let mut out: String = report
        .results
        .iter()
        .map(|result| cli_result(result, words))
        .collect();
    out.push_str(&format!("\n{}\n", cli_summary(&report.summary, words)));
    out
}

pub fn json(report: &RunReport) -> Result<String, String> {
    serde_json::to_string_pretty(report).map_err(|error| error.to_string())
}

/// JUnit : `testsuites > testsuite (une par requête) > testcase (un par test)`.
/// Une requête sans test, ou en erreur, donne aussi un testcase `request` : ses
/// tests réussis ne doivent pas cacher l'erreur.
pub fn junit(report: &RunReport, words: &dyn Words) -> String {
    let mut suites = String::new();
    let (mut total, mut failures, mut total_ms) = (0, 0, 0.0);
    let repeated = report.results.iter().any(|result| result.iteration > 0);
    for result in &report.results {
        let mut cases = result.tests.clone();
        if cases.is_empty() || result.error.is_some() {
            cases.push(RunnerTest {
                name: "request".into(),
                passed: result.error.is_none(),
                skipped: result.skipped && result.error.is_none(),
                error: result.error.as_ref().map(|error| words.error(error)),
            });
        }
        let failed = cases.iter().filter(|c| !c.passed && !c.skipped).count();
        let skipped = cases.iter().filter(|c| c.skipped).count();
        let ms = result.duration_ms.unwrap_or(0.0);
        total += cases.len();
        failures += failed;
        total_ms += ms;
        // GitLab confond les cas de même suite, classe et nom : l'itération les sépare.
        let name = xml_escape(&if repeated {
            format!("{} [{}]", result.name, result.iteration + 1)
        } else {
            result.name.clone()
        });
        let file = xml_escape(&result.id);
        // Sans extension : les lecteurs coupent la classe à son dernier point.
        let class = file
            .strip_suffix(".yaml")
            .and_then(|path| path.rsplit_once('.'))
            .map_or(file.as_str(), |(path, _)| path);
        suites.push_str(&format!(
            "  <testsuite name=\"{name}\" tests=\"{}\" failures=\"{failed}\" errors=\"0\" skipped=\"{skipped}\" time=\"{:.3}\">\n",
            cases.len(),
            ms / 1000.0
        ));
        for (index, case) in cases.iter().enumerate() {
            // La durée est celle de la requête : portée par son premier testcase.
            let time = if index == 0 { ms / 1000.0 } else { 0.0 };
            let open = format!(
                "    <testcase classname=\"{class}\" name=\"{}\" file=\"{file}\" time=\"{time:.3}\"",
                xml_escape(&case.name)
            );
            suites.push_str(&if case.skipped {
                format!("{open}><skipped/></testcase>\n")
            } else if case.passed {
                format!("{open}/>\n")
            } else {
                let message = xml_escape(case.error.as_deref().unwrap_or("failed"));
                format!("{open}><failure message=\"{message}\">{message}</failure></testcase>\n")
            });
        }
        suites.push_str("  </testsuite>\n");
    }
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<testsuites name=\"u-fetch\" tests=\"{total}\" failures=\"{failures}\" time=\"{:.3}\">\n{suites}</testsuites>\n",
        total_ms / 1000.0
    )
}

const STYLE: &str = ":root{color-scheme:light dark}body{font:14px system-ui,sans-serif;margin:24px}\
table{border-collapse:collapse;width:100%}td,th{text-align:left;vertical-align:top;padding:6px 10px;\
border-bottom:1px solid #8884}tr.fail{background:#f003}tr.skip{opacity:.6}button{margin-right:8px}";

/// Page HTML unique : CSS et filtre en ligne, aucune ressource distante.
pub fn html(report: &RunReport, words: &dyn Words) -> String {
    let word = |id: &str| xml_escape(&words.text(id, &[]));
    let mut rows = String::new();
    for result in &report.results {
        let state = if result.skipped {
            "skip"
        } else if result.passed() {
            "ok"
        } else {
            "fail"
        };
        let failures: Vec<String> = result
            .tests
            .iter()
            .filter(|test| !test.passed && !test.skipped)
            .map(|test| match &test.error {
                Some(error) => format!("{} — {error}", test.name),
                None => test.name.clone(),
            })
            .chain(result.error.as_ref().map(|error| words.error(error)))
            .map(|line| xml_escape(&line))
            .collect();
        rows.push_str(&format!(
            "<tr class=\"{state}\"><td>{}</td><td>{}</td><td>{}</td><td>{}/{}</td><td>{}</td></tr>\n",
            result.iteration + 1,
            xml_escape(&result.name),
            response(result).unwrap_or_default(),
            result.tests.iter().filter(|test| test.passed).count(),
            result.tests.len(),
            failures.join("<br>")
        ));
    }
    let title = word("report-title");
    let buttons: String = [
        ("all", "report-filter-all"),
        ("fail", "report-filter-failed"),
        ("ok", "report-filter-passed"),
    ]
    .iter()
    .map(|(state, id)| format!("<button onclick=\"show('{state}')\">{}</button>", word(id)))
    .collect();
    let heads: String = [
        "report-iteration",
        "report-request",
        "report-response",
        "report-tests",
        "report-failures",
    ]
    .iter()
    .map(|id| format!("<th>{}</th>", word(id)))
    .collect();
    format!(
        "<!doctype html>\n<html lang=\"{}\"><head><meta charset=\"utf-8\"><title>{title}</title><style>{STYLE}</style></head>\n\
         <body><h1>{title}</h1><p>{}</p><p>{buttons}</p>\n\
         <table><thead><tr>{heads}</tr></thead><tbody>\n{rows}</tbody></table>\n\
         <script>function show(k){{for(const tr of document.querySelectorAll('tbody tr'))tr.hidden=k!=='all'&&tr.className!==k}}</script></body></html>\n",
        word("report-lang"),
        xml_escape(&cli_summary(&report.summary, words)),
    )
}
