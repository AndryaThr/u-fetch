//! Rapports d'un `RunReport` : CLI, JSON, JUnit XML et HTML autonome.

use crate::{ItemResult, RunReport};

fn text(value: &str, max: usize) -> String {
    if value.chars().count() <= max {
        value.to_owned()
    } else {
        format!("{}…", value.chars().take(max).collect::<String>())
    }
}

fn xml_escape(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}

fn html_escape(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// Sortie lisible (une ligne par requête + bilan).
pub fn cli(report: &RunReport) -> String {
    let mut out = String::new();
    for result in &report.results {
        let mark = if result.skipped {
            "-"
        } else if result.passed() {
            "✓"
        } else {
            "✗"
        };
        out.push_str(&format!(
            "{mark} [{}] {} ({})\n",
            result.iteration + 1,
            result.name,
            result.id
        ));
        for test in &result.tests {
            let state = if test.skipped {
                "skip"
            } else if test.passed {
                "pass"
            } else {
                "fail"
            };
            out.push_str(&format!("    {state} {}", test.name));
            if let Some(error) = &test.error {
                out.push_str(&format!(" — {error}"));
            }
            out.push('\n');
        }
        if let Some(error) = &result.error {
            out.push_str(&format!("    erreur: {error}\n"));
        }
    }
    let s = &report.summary;
    out.push_str(&format!(
        "\n{} requêtes : {} réussies, {} échouées, {} ignorées ; {} tests ({} en échec)\n",
        s.requests, s.passed, s.failed, s.skipped, s.tests, s.failed_tests
    ));
    out
}

pub fn json(report: &RunReport) -> Result<String, String> {
    serde_json::to_string_pretty(report).map_err(|error| error.to_string())
}

fn testcase(
    result: &ItemResult,
    name: &str,
    passed: bool,
    skipped: bool,
    error: Option<&str>,
) -> String {
    let classname = xml_escape(&format!("{} ({})", result.name, result.id));
    let name = xml_escape(name);
    if skipped {
        format!("    <testcase classname=\"{classname}\" name=\"{name}\"><skipped/></testcase>\n")
    } else if passed {
        format!("    <testcase classname=\"{classname}\" name=\"{name}\"/>\n")
    } else {
        let message = xml_escape(error.unwrap_or("test en échec"));
        format!(
            "    <testcase classname=\"{classname}\" name=\"{name}\"><failure message=\"{message}\"/></testcase>\n"
        )
    }
}

/// JUnit : `testsuites > testsuite (une par requête) > testcase (un par test)`.
/// Une requête sans test donne un testcase `request`;
pub fn junit(report: &RunReport) -> String {
    let mut suites = String::new();
    let mut total = 0usize;
    let mut failures = 0usize;
    for (index, result) in report.results.iter().enumerate() {
        let mut cases = String::new();
        if result.tests.is_empty() {
            let ok = result.error.is_none() && !result.skipped;
            cases.push_str(&testcase(
                result,
                "request",
                ok,
                result.skipped,
                result.error.as_deref(),
            ));
            total += 1;
            failures += usize::from(!ok && !result.skipped);
        } else {
            for test in &result.tests {
                cases.push_str(&testcase(
                    result,
                    &test.name,
                    test.passed,
                    test.skipped,
                    test.error.as_deref(),
                ));
                total += 1;
                failures += usize::from(!test.passed && !test.skipped);
            }
        }
        suites.push_str(&format!(
            "  <testsuite name=\"{}\" tests=\"{}\" failures=\"{}\" skipped=\"{}\">\n{}",
            xml_escape(&result.name),
            result.tests.len().max(1),
            result
                .tests
                .iter()
                .filter(|test| !test.passed && !test.skipped)
                .count()
                .max(usize::from(
                    !result.passed() && result.tests.is_empty() && !result.skipped
                )),
            result.tests.iter().filter(|test| test.skipped).count(),
            cases
        ));
        suites.push_str("  </testsuite>\n");
        let _ = index;
    }
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<testsuites name=\"u-fetch\" tests=\"{total}\" failures=\"{failures}\">\n{suites}</testsuites>\n"
    )
}

/// Page HTML unique : CSS et filtre en ligne, aucune ressource distante.
pub fn html(report: &RunReport) -> String {
    let mut rows = String::new();
    for result in &report.results {
        let state = if result.skipped {
            "skip"
        } else if result.passed() {
            "ok"
        } else {
            "fail"
        };
        rows.push_str(&format!(
            "<tr class=\"{state}\" data-state=\"{state}\"><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td></tr>\n",
            result.iteration + 1,
            html_escape(&result.name),
            result.tests.len(),
            result.tests.iter().filter(|test| test.passed).count(),
            html_escape(result.error.as_deref().unwrap_or(""))
        ));
    }
    let summary = &report.summary;
    format!(
        "<!doctype html>\n<html lang=\"fr\"><head><meta charset=\"utf-8\"><title>u-fetch runner</title>\n<style>body{{font:14px system-ui,sans-serif;margin:24px;color:#111;background:#fff}}table{{border-collapse:collapse;width:100%}}td,th{{text-align:left;padding:6px 10px;border-bottom:1px solid #ddd}}tr.fail{{background:#fee}}tr.skip{{color:#666}}button{{margin-right:8px}}</style></head>\n<body><h1>Rapport d’exécution</h1><p id=\"summary\"></p><p><button onclick=\"filter('all')\">Tout</button><button onclick=\"filter('fail')\">Échecs</button><button onclick=\"filter('ok')\">Réussites</button></p>\n<table><thead><tr><th>Itération</th><th>Requête</th><th>Tests</th><th>Réussis</th><th>Erreur</th></tr></thead><tbody>\n{rows}</tbody></table>\n<script>const s={{iterations:{},requests:{},passed:{},failed:{},skipped:{},tests:{},failedTests:{}}};document.getElementById('summary').textContent=JSON.stringify(s);function filter(k){{for(const tr of document.querySelectorAll('tbody tr'))tr.style.display=k==='all'||tr.dataset.state===k?'':'none';}}</script></body></html>\n",
        summary.iterations,
        summary.requests,
        summary.passed,
        summary.failed,
        summary.skipped,
        summary.tests,
        summary.failed_tests
    )
}

#[allow(dead_code)]
fn _keep_text(value: &str) -> String {
    text(value, 120)
}
