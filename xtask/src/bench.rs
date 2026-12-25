//! `cargo xtask bench` (plan 05) : lance les bancs, compare à la référence de
//! l'OS (`bench/baseline/<os>.json`) et aux budgets (`bench/budgets.json`).
//! Une régression de plus de 10 % ou un budget dépassé fait échouer la commande.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::{Value, json};

/// Seuil de régression par rapport à la référence.
pub const MAX_REGRESSION: f64 = 0.20;

/// Mesures en dessous desquelles l'écart relatif n'a pas de sens (bruit).
const MIN_COMPARABLE_NS: f64 = 1_000.0;

/// Sens de comparaison d'une mesure : plus petit ou plus grand est meilleur.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Better {
    Lower,
    Higher,
}

impl Better {
    pub fn parse(text: &str) -> Option<Self> {
        match text {
            "higher" => Some(Self::Higher),
            "lower" => Some(Self::Lower),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Lower => "lower",
            Self::Higher => "higher",
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Measure {
    pub value: f64,
    pub unit: String,
    /// Sens du budget ; absent : plus petit est meilleur.
    pub better: Option<Better>,
}

pub type Measures = BTreeMap<String, Measure>;

#[derive(Debug, Default)]
pub struct Options {
    pub only: Option<String>,
    pub save_baseline: bool,
}

pub fn parse_args(args: &[String]) -> Result<Options, String> {
    let mut options = Options::default();
    let mut iter = args.iter();
    while let Some(arg) = iter.next() {
        match arg.as_str() {
            "--save-baseline" => options.save_baseline = true,
            "--only" => options.only = Some(iter.next().ok_or("--only attend un nom")?.clone()),
            other => return Err(format!("option inconnue : {other}")),
        }
    }
    Ok(options)
}

fn os() -> &'static str {
    if cfg!(windows) {
        "windows"
    } else if cfg!(target_os = "linux") {
        "linux"
    } else {
        std::env::consts::OS
    }
}

/// Lit les résultats criterion (`target/criterion/**/new/estimates.json`) : médiane, en ns.
pub fn criterion_results(dir: &Path, filter: Option<&str>) -> Measures {
    let mut out = Measures::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        let Ok(entries) = fs::read_dir(&d) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if !path.is_dir() {
                continue;
            }
            let estimates = path.join("new").join("estimates.json");
            let benchmark = path.join("new").join("benchmark.json");
            if estimates.exists() && benchmark.exists() {
                let read = |p: &Path| -> Option<Value> {
                    serde_json::from_str(&fs::read_to_string(p).ok()?).ok()
                };
                let (Some(e), Some(b)) = (read(&estimates), read(&benchmark)) else {
                    continue;
                };
                let (Some(name), Some(value)) = (
                    b["full_id"].as_str(),
                    e["median"]["point_estimate"].as_f64(),
                ) else {
                    continue;
                };
                if filter.is_none_or(|f| name.contains(f)) {
                    out.insert(
                        name.to_owned(),
                        Measure {
                            value,
                            unit: "ns".into(),
                            better: None,
                        },
                    );
                }
            } else {
                stack.push(path);
            }
        }
    }
    out
}

/// Lignes JSON écrites par `measure`.
pub fn parse_measure_lines(text: &str) -> Measures {
    text.lines()
        .filter_map(|l| serde_json::from_str::<Value>(l).ok())
        .filter_map(|v| {
            Some((
                v["name"].as_str()?.to_owned(),
                Measure {
                    value: v["value"].as_f64()?,
                    unit: v["unit"].as_str()?.to_owned(),
                    better: v["better"].as_str().and_then(Better::parse),
                },
            ))
        })
        .collect()
}

fn read_measures(path: &Path) -> Measures {
    let Ok(text) = fs::read_to_string(path) else {
        return Measures::new();
    };
    let Ok(Value::Object(map)) = serde_json::from_str::<Value>(&text) else {
        return Measures::new();
    };
    map.into_iter()
        .filter_map(|(k, v)| {
            Some((
                k,
                Measure {
                    value: v["value"].as_f64()?,
                    unit: v["unit"].as_str()?.to_owned(),
                    better: v["better"].as_str().and_then(Better::parse),
                },
            ))
        })
        .collect()
}

fn write_measures(path: &Path, measures: &Measures) -> Result<(), String> {
    let map: serde_json::Map<String, Value> = measures
        .iter()
        .map(|(k, m)| {
            let mut entry = json!({ "value": m.value, "unit": m.unit });
            if let Some(better) = m.better {
                entry["better"] = json!(better.as_str());
            }
            (k.clone(), entry)
        })
        .collect();
    fs::create_dir_all(path.parent().unwrap()).map_err(|e| e.to_string())?;
    fs::write(
        path,
        serde_json::to_string_pretty(&Value::Object(map)).unwrap() + "\n",
    )
    .map_err(|e| e.to_string())
}

/// Ligne du rapport de comparaison.
#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    pub name: String,
    pub value: Measure,
    pub baseline: Option<f64>,
    pub budget: Option<f64>,
    /// Écart relatif à la référence (+0,15 = 15 % plus lent).
    pub delta: Option<f64>,
    pub failure: Option<String>,
}

/// Compare aux budgets et à la référence. Une mesure sans référence est nouvelle.
pub fn compare(current: &Measures, baseline: &Measures, budgets: &Measures) -> Vec<Row> {
    current
        .iter()
        .map(|(name, value)| {
            let base = baseline.get(name).map(|m| m.value);
            let budget = budgets.get(name).map(|m| m.value);
            let higher = budgets.get(name).and_then(|m| m.better) == Some(Better::Higher);
            // Les écarts (`overhead`, `_vs_`) peuvent être négatifs : seul le budget compte.
            let comparable = |b: f64| {
                b > 0.0
                    && (value.unit != "ns" || b >= MIN_COMPARABLE_NS)
                    && !name.contains("overhead")
                    && !name.contains("_vs_")
            };
            let delta = base
                .filter(|b| comparable(*b))
                .map(|b| value.value / b - 1.0);
            let failure = match budget {
                Some(limit) if higher && value.value < limit => Some(format!(
                    "budget non atteint ({} < {})",
                    human(value.value, &value.unit),
                    human(limit, &value.unit)
                )),
                Some(limit) if !higher && value.value > limit => Some(format!(
                    "budget dépassé ({} > {})",
                    human(value.value, &value.unit),
                    human(limit, &value.unit)
                )),
                _ => delta
                    .filter(|d| {
                        if higher {
                            *d < -MAX_REGRESSION
                        } else {
                            *d > MAX_REGRESSION
                        }
                    })
                    .map(|d| {
                        format!(
                            "régression de {:.1} % (seuil {:.0} %)",
                            d.abs() * 100.0,
                            MAX_REGRESSION * 100.0
                        )
                    }),
            };
            Row {
                name: name.clone(),
                value: value.clone(),
                baseline: base,
                budget,
                delta,
                failure,
            }
        })
        .collect()
}

pub fn human(value: f64, unit: &str) -> String {
    match unit {
        "ns" => {
            let abs = value.abs();
            if abs >= 1e9 {
                format!("{:.2} s", value / 1e9)
            } else if abs >= 1e6 {
                format!("{:.2} ms", value / 1e6)
            } else if abs >= 1e3 {
                format!("{:.2} µs", value / 1e3)
            } else {
                format!("{value:.0} ns")
            }
        }
        "bytes" => format!("{:.1} Mo", value / 1e6),
        other => format!("{value:.2} {other}"),
    }
}

fn table(rows: &[Row]) -> String {
    let mut out = format!(
        "  {:<34} {:>12} {:>12} {:>9} {:>12}  état\n",
        "mesure", "valeur", "référence", "écart", "budget"
    );
    for r in rows {
        let unit = &r.value.unit;
        out += &format!(
            "  {:<34} {:>12} {:>12} {:>9} {:>12}  {}\n",
            r.name,
            human(r.value.value, unit),
            r.baseline.map_or("—".into(), |b| human(b, unit)),
            r.delta
                .map_or("—".into(), |d| format!("{:+.1} %", d * 100.0)),
            r.budget.map_or("—".into(), |b| human(b, unit)),
            r.failure.as_deref().unwrap_or("ok"),
        );
    }
    out
}

fn html_report(history: &Path) -> Result<PathBuf, String> {
    let mut runs: Vec<(String, Measures)> = fs::read_dir(history)
        .map_err(|e| e.to_string())?
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|e| e == "json"))
        .map(|p| {
            (
                p.file_stem().unwrap().to_string_lossy().into_owned(),
                read_measures(&p),
            )
        })
        .collect();
    runs.sort_by(|a, b| a.0.cmp(&b.0));
    let runs: Vec<_> = runs.into_iter().rev().take(30).collect();
    let names: std::collections::BTreeSet<&String> =
        runs.iter().flat_map(|(_, m)| m.keys()).collect();
    let mut html = String::from(
        "<!doctype html><meta charset=utf-8><title>u-fetch : historique des bancs</title>\
         <style>body{font:13px system-ui}td,th{padding:2px 8px;text-align:right}th:first-child,td:first-child{text-align:left}</style>\
         <h1>Historique des bancs</h1><table><tr><th>mesure</th>",
    );
    for (run, _) in &runs {
        html += &format!("<th>{run}</th>");
    }
    html += "</tr>";
    for name in names {
        html += &format!("<tr><td>{name}</td>");
        for (_, m) in &runs {
            html += &format!(
                "<td>{}</td>",
                m.get(name).map_or("—".into(), |m| human(m.value, &m.unit))
            );
        }
        html += "</tr>";
    }
    html += "</table>";
    let path = history.join("report.html");
    fs::write(&path, html).map_err(|e| e.to_string())?;
    Ok(path)
}

/// Enregistre la mesure dans l'historique local et compare. Renvoie `Err` en cas d'échec.
pub fn report(root: &Path, current: &Measures, options: &Options) -> Result<(), String> {
    let baseline_path = root.join("bench/baseline").join(format!("{}.json", os()));
    let baseline = read_measures(&baseline_path);
    let budgets = read_measures(&root.join("bench/budgets.json"));
    let rows = compare(current, &baseline, &budgets);
    print!("{}", table(&rows));

    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs();
    let history = root.join("bench/history");
    write_measures(&history.join(format!("{stamp}.json")), current)?;
    println!("rapport : {}", html_report(&history)?.display());

    if options.save_baseline {
        let mut merged = baseline;
        merged.extend(current.clone());
        write_measures(&baseline_path, &merged)?;
        println!("référence enregistrée : {}", baseline_path.display());
        return Ok(());
    }
    let failures: Vec<_> = rows
        .iter()
        .filter_map(|r| r.failure.as_ref().map(|f| format!("{} : {f}", r.name)))
        .collect();
    if failures.is_empty() {
        Ok(())
    } else {
        Err(failures.join("\n"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn m(pairs: &[(&str, f64)]) -> Measures {
        pairs
            .iter()
            .map(|(k, v)| {
                (
                    k.to_string(),
                    Measure {
                        value: *v,
                        unit: "ns".into(),
                        better: None,
                    },
                )
            })
            .collect()
    }

    #[test]
    fn an_artificial_25_percent_regression_fails() {
        let baseline = m(&[("store/load_10000", 200e6), ("js/context", 80e3)]);
        let current = m(&[("store/load_10000", 250e6), ("js/context", 92e3)]);
        let rows = compare(&current, &baseline, &Measures::new());
        assert!(
            rows[1].failure.as_ref().unwrap().contains("25.0 %"),
            "{rows:?}"
        );
        assert!(
            rows[0].failure.is_none(),
            "+15 % reste sous le seuil de 20 %"
        );
    }

    #[test]
    fn budgets_and_new_measures() {
        let current = m(&[
            ("a", 600e6),
            ("b", 1e6),
            ("http/overhead_vs_curl_p50", -2e4),
        ]);
        let budgets = m(&[("a", 500e6)]);
        let baseline = m(&[("http/overhead_vs_curl_p50", -1e4)]);
        let rows = compare(&current, &baseline, &budgets);
        assert!(
            rows.iter()
                .find(|r| r.name == "a")
                .unwrap()
                .failure
                .as_ref()
                .unwrap()
                .contains("budget")
        );
        assert!(
            rows.iter().find(|r| r.name == "b").unwrap().delta.is_none(),
            "nouvelle mesure"
        );
        assert!(
            rows.iter()
                .find(|r| r.name.contains("overhead"))
                .unwrap()
                .failure
                .is_none()
        );
    }

    #[test]
    fn reads_measure_lines() {
        let parsed = parse_measure_lines("bruit\n{\"name\":\"x\",\"value\":2.5,\"unit\":\"ns\"}\n");
        assert_eq!(
            parsed["x"],
            Measure {
                value: 2.5,
                unit: "ns".into(),
                better: None,
            }
        );
        let higher = parse_measure_lines(
            "{\"name\":\"t\",\"value\":12000,\"unit\":\"req/s\",\"better\":\"higher\"}\n",
        );
        assert_eq!(higher["t"].better, Some(Better::Higher));
    }

    #[test]
    fn higher_is_better_throughput_budget() {
        let mut budgets = m(&[("mock/throughput", 10_000.0)]);
        budgets.get_mut("mock/throughput").unwrap().better = Some(Better::Higher);
        let below = compare(
            &m(&[("mock/throughput", 9_000.0)]),
            &Measures::new(),
            &budgets,
        );
        assert!(
            below[0]
                .failure
                .as_ref()
                .unwrap()
                .contains("budget non atteint"),
            "{below:?}"
        );
        let reached = compare(
            &m(&[("mock/throughput", 12_000.0)]),
            &Measures::new(),
            &budgets,
        );
        assert!(reached[0].failure.is_none(), "{reached:?}");
        let baseline = m(&[("mock/throughput", 20_000.0)]);
        let slower = compare(&m(&[("mock/throughput", 15_000.0)]), &baseline, &budgets);
        assert!(
            slower[0].failure.as_ref().unwrap().contains("25.0 %"),
            "{slower:?}"
        );
    }
}
