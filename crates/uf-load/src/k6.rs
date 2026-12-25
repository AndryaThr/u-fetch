//! Export d'un test de charge en script k6.

use std::fmt::Write as _;

use uf_exec::{PartValue, RequestBody, ResolvedRequest};
use uf_model::CoreError;
use uf_model::load::LoadTest;

use crate::plan::Plan;

/// Séparateur d'un formulaire écrit en clair dans le script.
const BOUNDARY: &str = "ufetch-form";

/// Requête à écrire dans le script.
#[derive(Debug, Clone)]
pub struct Step {
    pub name: String,
    pub request: ResolvedRequest,
}

/// Valeur secrète et variable d'environnement qui la remplace dans le script.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Secret {
    pub variable: String,
    pub value: String,
}

/// Chaîne JavaScript.
fn string(text: &str) -> String {
    serde_json::Value::from(text).to_string()
}

/// Chaîne JavaScript où chaque valeur secrète devient `__ENV.<variable>`.
fn masked(text: &str, secrets: &[Secret]) -> String {
    let found = secrets
        .iter()
        .filter_map(|secret| Some((text.find(&secret.value)?, secret)))
        // À la même place, la plus longue : une valeur peut en contenir une autre.
        .min_by_key(|(at, secret)| (*at, usize::MAX - secret.value.len()));
    let Some((at, secret)) = found else {
        return string(text);
    };
    let mut parts = Vec::new();
    if at > 0 {
        parts.push(string(&text[..at]));
    }
    parts.push(format!("__ENV.{}", secret.variable));
    let rest = &text[at + secret.value.len()..];
    if !rest.is_empty() {
        parts.push(masked(rest, secrets));
    }
    parts.join(" + ")
}

fn seconds(value: f64) -> String {
    string(&format!("{value}s"))
}

/// `options` du script : même rythme, mêmes limites.
fn options(test: &LoadTest, plan: &Plan, steps: usize) -> String {
    let (rate, stages) = plan.rate_and_stages();
    let duration = plan.duration().map(|duration| duration.as_secs_f64());
    let list = |target: &dyn Fn(f64) -> String| -> String {
        stages
            .iter()
            .map(|(secs, to)| {
                format!(
                    "{{ duration: {}, target: {} }}",
                    seconds(*secs),
                    target(*to)
                )
            })
            .collect::<Vec<_>>()
            .join(", ")
    };
    let peak = plan.peak();
    let scenario = if let Some(rate) = rate {
        // k6 compte des passages entiers : `steps` requêtes toutes les `steps`
        // secondes. Un débit fractionnaire s'exprime sur mille fois plus de temps.
        let whole = |rate: f64| rate.fract() == 0.0;
        let exact = whole(rate) && stages.iter().all(|(_, to)| whole(*to));
        let scale = if exact { 1.0 } else { 1_000.0 };
        let unit = seconds(steps as f64 * scale);
        let count = |rate: f64| format!("{:.0}", rate * scale);
        let users = format!("preAllocatedVUs: {peak}, maxVUs: {peak}");
        if stages.is_empty() {
            format!(
                "{{ executor: \"constant-arrival-rate\", rate: {}, timeUnit: {unit}, duration: {}, {users} }}",
                count(rate),
                seconds(duration.unwrap_or(600.0)),
            )
        } else {
            format!(
                "{{ executor: \"ramping-arrival-rate\", startRate: {}, timeUnit: {unit}, stages: [{}], {users} }}",
                count(rate),
                list(&count),
            )
        }
    } else if !stages.is_empty() {
        format!(
            "{{ executor: \"ramping-vus\", startVUs: {}, stages: [{}] }}",
            plan.vus(),
            list(&|to| format!("{to:.0}")),
        )
    } else if let Some(iterations) = plan.iterations() {
        format!(
            "{{ executor: \"shared-iterations\", vus: {peak}, iterations: {iterations}, maxDuration: {} }}",
            seconds(duration.unwrap_or(600.0)),
        )
    } else {
        format!(
            "{{ executor: \"constant-vus\", vus: {peak}, duration: {} }}",
            seconds(duration.unwrap_or_default()),
        )
    };
    let limits = test.thresholds.as_ref();
    let mut durations = Vec::new();
    for (percent, limit) in [
        (50, limits.and_then(|l| l.max_p50_ms)),
        (90, limits.and_then(|l| l.max_p90_ms)),
        (99, limits.and_then(|l| l.max_p99_ms)),
    ] {
        if let Some(limit) = limit {
            durations.push(string(&format!("p({percent})<={limit}")));
        }
    }
    let errors = limits.and_then(|l| l.max_error_rate).unwrap_or(0.0);
    let mut out = format!(
        "export const options = {{\n  scenarios: {{ load: {scenario} }},\n  thresholds: {{\n    http_req_failed: [{}],\n",
        string(&format!("rate<={errors}"))
    );
    if !durations.is_empty() {
        let _ = writeln!(out, "    http_req_duration: [{}],", durations.join(", "));
    }
    if let Some(rps) = limits.and_then(|l| l.min_rps) {
        let _ = writeln!(out, "    http_reqs: [{}],", string(&format!("rate>={rps}")));
    }
    out.push_str("  },\n");
    out.push_str(
        "  summaryTrendStats: [\"avg\", \"min\", \"med\", \"p(90)\", \"p(99)\", \"max\"],\n",
    );
    out.push_str("};\n");
    out
}

/// Script k6 qui envoie les mêmes requêtes au même rythme. Les fichiers joints
/// sont lus à leur place d'origine, et les secrets dans l'environnement de k6.
pub fn k6(
    test: &LoadTest,
    steps: &[Step],
    secrets: &[Secret],
    notes: &[&str],
) -> Result<String, CoreError> {
    let plan = Plan::new(test)?;
    let unsupported = |feature: &str| CoreError::new("load-k6-unsupported").arg("feature", feature);
    let mut files = String::new();
    let mut count = 0;
    // `open` n'est permis qu'au chargement du script.
    let mut file = |path: &std::path::Path, mode: &str| {
        count += 1;
        let _ = writeln!(
            files,
            "const file{count} = open({}{mode});",
            string(&path.to_string_lossy())
        );
        format!("file{count}")
    };
    let mut calls = String::new();
    for step in steps {
        let request = &step.request;
        if request.digest.is_some() {
            return Err(unsupported("digest"));
        }
        let mut headers: Vec<String> = request
            .headers
            .iter()
            .map(|header| {
                format!(
                    "{}: {}",
                    string(&header.name),
                    masked(&header.value, secrets)
                )
            })
            .collect();
        let body = match &request.body {
            RequestBody::None => "null".to_owned(),
            RequestBody::Bytes(bytes) => {
                let text = std::str::from_utf8(bytes).map_err(|_| unsupported("binary"))?;
                masked(text, secrets)
            }
            RequestBody::File(path) => file(path, ", \"b\""),
            RequestBody::Form(parts) => {
                let any_file = parts
                    .iter()
                    .any(|part| matches!(part.value, PartValue::File(_)));
                if !any_file {
                    // k6 encoderait en `x-www-form-urlencoded` un objet sans fichier.
                    headers.push(format!(
                        "\"Content-Type\": \"multipart/form-data; boundary={BOUNDARY}\""
                    ));
                }
                let mut fields: Vec<String> = Vec::new();
                let mut names: Vec<&str> = Vec::new();
                let mut raw = String::new();
                for part in parts {
                    // k6 décrit un formulaire par un objet : un nom n'y est qu'une fois.
                    if any_file && names.contains(&part.name.as_str()) {
                        return Err(unsupported("form"));
                    }
                    names.push(&part.name);
                    let value = match &part.value {
                        PartValue::Text(text) => {
                            let _ = write!(
                                raw,
                                "--{BOUNDARY}\r\nContent-Disposition: form-data; name=\"{}\"\r\n",
                                part.name.replace('"', "%22")
                            );
                            if let Some(kind) = &part.content_type {
                                let _ = write!(raw, "Content-Type: {kind}\r\n");
                            }
                            let _ = write!(raw, "\r\n{text}\r\n");
                            masked(text, secrets)
                        }
                        PartValue::File(path) => {
                            let name = path.file_name().unwrap_or_default().to_string_lossy();
                            let kind = part
                                .content_type
                                .as_deref()
                                .unwrap_or("application/octet-stream");
                            format!(
                                "http.file({}, {}, {})",
                                file(path, ", \"b\""),
                                string(&name),
                                string(kind)
                            )
                        }
                    };
                    fields.push(format!("{}: {value}", string(&part.name)));
                }
                if any_file {
                    format!("{{ {} }}", fields.join(", "))
                } else {
                    masked(&format!("{raw}--{BOUNDARY}--\r\n"), secrets)
                }
            }
        };
        let method = request.method.trim().to_ascii_uppercase();
        let url = masked(&request.url, secrets);
        let redirects = match request.settings.follow_redirects {
            Some(false) => ", redirects: 0",
            _ => "",
        };
        let timeout = request
            .settings
            .timeout_ms
            .filter(|ms| *ms > 0)
            .map(|ms| format!(", timeout: \"{ms}ms\""))
            .unwrap_or_default();
        let params = format!(
            "{{ headers: {{ {} }}, tags: {{ name: {} }}{redirects}{timeout} }}",
            headers.join(", "),
            string(&step.name)
        );
        let call = match method.as_str() {
            "GET" if request.body == RequestBody::None => format!("http.get({url}, {params})"),
            "POST" => format!("http.post({url}, {body}, {params})"),
            _ => format!("http.request({}, {url}, {body}, {params})", string(&method)),
        };
        let _ = writeln!(
            calls,
            "  check({call}, {{ {}: (r) => r.status > 0 && r.status < 400 }});",
            string(&step.name)
        );
    }
    let mut out = format!("// {}\n", test.name.replace(['\r', '\n'], " "));
    for note in notes {
        let _ = writeln!(out, "// {note}");
    }
    let used: Vec<&str> = secrets
        .iter()
        .filter(|secret| calls.contains(&format!("__ENV.{}", secret.variable)))
        .map(|secret| secret.variable.as_str())
        .collect();
    if !used.is_empty() {
        let given: String = used.iter().map(|name| format!(" -e {name}=…")).collect();
        let _ = writeln!(out, "// k6 run{given} script.js");
    }
    out.push_str("import http from \"k6/http\";\nimport { check } from \"k6\";\n\n");
    let insecure = steps
        .iter()
        .any(|step| step.request.settings.verify_tls == Some(false));
    let mut options = options(test, &plan, steps.len());
    if insecure {
        options = options.replace("};\n", "  insecureSkipTLSVerify: true,\n};\n");
    }
    out.push_str(&options);
    if !files.is_empty() {
        let _ = write!(out, "\n{files}");
    }
    let _ = write!(out, "\nexport default function () {{\n{calls}}}\n");
    Ok(out)
}
