//! Rapport d'une campagne, lots envoyés en direct et comparaison de deux rapports.

use std::collections::BTreeMap;

use hdrhistogram::Histogram;
use serde::{Deserialize, Serialize};
use uf_model::CoreError;
use uf_model::load::LoadThresholds;
use uf_runner::report::Words;

/// Version du format JSON d'un rapport.
pub const FORMAT: u32 = 1;

/// Latences en millisecondes des réponses reçues.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct Latency {
    pub min: f64,
    pub mean: f64,
    pub p50: f64,
    pub p90: f64,
    pub p99: f64,
    pub max: f64,
}

impl Latency {
    /// Résumé d'un histogramme en microsecondes ; tout à zéro s'il est vide.
    pub(crate) fn of(histogram: &Histogram<u64>) -> Self {
        if histogram.is_empty() {
            return Self::default();
        }
        let ms = |micros: u64| micros as f64 / 1_000.0;
        let quantile = |q| ms(histogram.value_at_quantile(q));
        Self {
            min: ms(histogram.min()),
            mean: histogram.mean() / 1_000.0,
            p50: quantile(0.50),
            p90: quantile(0.90),
            p99: quantile(0.99),
            max: ms(histogram.max()),
        }
    }
}

/// Mesures d'une requête du scénario, ou de toutes.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct RequestReport {
    pub name: String,
    pub requests: f64,
    pub errors: f64,
    /// Requêtes par seconde.
    pub rps: f64,
    /// Octets de body reçus.
    pub bytes: f64,
    pub latency: Latency,
}

/// Un instant de la campagne : ce qui s'est passé depuis l'instant précédent.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct LoadSample {
    /// Millisecondes depuis le départ.
    pub at: f64,
    /// Utilisateurs virtuels au travail.
    pub active: u32,
    pub rps: f64,
    pub errors: f64,
    pub p50: f64,
    pub p99: f64,
}

/// Total depuis le départ, envoyé plusieurs fois par seconde.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct LoadBatch {
    /// Millisecondes depuis le départ.
    pub elapsed: f64,
    pub active: u32,
    pub total: RequestReport,
    /// Échecs par code : statut HTTP, code d'erreur, ou `test:<nom>`.
    pub failures: BTreeMap<String, f64>,
    /// Point à ajouter à la chronologie.
    pub sample: Option<LoadSample>,
}

/// Connexions d'une campagne temps réel.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct RealtimeReport {
    /// Connexions ouvertes, reconnexions comprises.
    pub connections: f64,
    pub refused: f64,
    /// Connexions perdues avant la fin.
    pub disconnections: f64,
    /// Part des connexions perdues, entre 0 et 1.
    pub disconnection_rate: f64,
    pub sent: f64,
    pub received: f64,
    /// Messages reçus par seconde.
    pub message_rate: f64,
}

/// Limite franchie.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct Breach {
    /// `errorRate`, `p50`, `p90`, `p99` ou `rps`.
    pub metric: String,
    pub value: f64,
    pub limit: f64,
}

/// Rapport d'une campagne : ce qui est gardé, comparé et exporté.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct LoadReport {
    pub format: u32,
    pub id: String,
    pub name: String,
    pub scenario: String,
    /// Version mesurée (branche, étiquette…), pour s'y retrouver en comparant.
    pub label: Option<String>,
    /// Millisecondes Unix.
    pub started_at: f64,
    /// Durée en millisecondes.
    pub duration: f64,
    /// Plus grand nombre d'utilisateurs virtuels.
    pub vus: u32,
    /// Débit demandé, en requêtes par seconde.
    pub rate: Option<f64>,
    /// Passages complets du scénario.
    pub iterations: f64,
    /// Départs abandonnés : tous les utilisateurs virtuels étaient pris.
    pub dropped: f64,
    pub total: RequestReport,
    pub requests: Vec<RequestReport>,
    pub statuses: BTreeMap<String, f64>,
    pub failures: BTreeMap<String, f64>,
    pub timeline: Vec<LoadSample>,
    pub realtime: Option<RealtimeReport>,
    pub breaches: Vec<Breach>,
    /// Arrêtée par l'utilisateur.
    pub stopped: bool,
}

impl LoadReport {
    /// Relit un rapport JSON.
    pub fn parse(text: &str) -> Result<Self, CoreError> {
        let invalid =
            |message: String| CoreError::new("load-report-invalid").arg("message", message);
        let report: Self =
            serde_json::from_str(text).map_err(|error| invalid(error.to_string()))?;
        if report.format != FORMAT {
            return Err(invalid(format!("format {}", report.format)));
        }
        Ok(report)
    }

    pub fn error_rate(&self) -> f64 {
        if self.total.requests == 0.0 {
            return 0.0;
        }
        self.total.errors / self.total.requests
    }

    /// Limites franchies. Sans `maxErrorRate`, aucun échec n'est toléré ; une
    /// campagne qui n'a rien mesuré échoue aussi.
    pub(crate) fn breaches(&self, limits: Option<&LoadThresholds>) -> Vec<Breach> {
        let latency = &self.total.latency;
        let mut out = Vec::new();
        let mut limit = |metric: &str, value: f64, limit: Option<f64>, over: bool| {
            if let Some(limit) = limit
                && (if over { value > limit } else { value < limit })
            {
                out.push(Breach {
                    metric: metric.into(),
                    value,
                    limit,
                });
            }
        };
        let errors = limits.and_then(|l| l.max_error_rate).unwrap_or(0.0);
        limit("errorRate", self.error_rate(), Some(errors), true);
        limit("p50", latency.p50, limits.and_then(|l| l.max_p50_ms), true);
        limit("p90", latency.p90, limits.and_then(|l| l.max_p90_ms), true);
        limit("p99", latency.p99, limits.and_then(|l| l.max_p99_ms), true);
        limit("rps", self.total.rps, limits.and_then(|l| l.min_rps), false);
        out
    }
}

/// Écart d'une mesure entre deux rapports.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct ComparisonRow {
    /// Requête concernée ; `None` : toutes.
    pub request: Option<String>,
    /// `rps`, `p50`, `p90`, `p99` ou `errorRate`.
    pub metric: String,
    pub before: f64,
    pub after: f64,
    /// Écart relatif (0,1 : 10 % de plus) ; absent si `before` est nul.
    pub change: Option<f64>,
    pub regression: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct LoadComparison {
    pub rows: Vec<ComparisonRow>,
    pub regressions: u32,
}

impl LoadComparison {
    /// Compare `after` à sa référence `before`. Au-delà de `tolerance` (0,1 : 10 %),
    /// un débit en baisse ou une latence en hausse est une régression ; la part
    /// d'échecs se compare en points (0,01 : un point de plus).
    pub fn between(before: &LoadReport, after: &LoadReport, tolerance: f64) -> Self {
        let mut rows = compare(None, &before.total, &after.total, tolerance);
        if before.requests.len() > 1 || after.requests.len() > 1 {
            for request in &after.requests {
                if let Some(old) = before.requests.iter().find(|r| r.name == request.name) {
                    rows.extend(compare(Some(&request.name), old, request, tolerance));
                }
            }
        }
        let regressions = rows.iter().filter(|row| row.regression).count();
        Self {
            rows,
            regressions: u32::try_from(regressions).unwrap_or(u32::MAX),
        }
    }
}

fn compare(
    name: Option<&str>,
    before: &RequestReport,
    after: &RequestReport,
    tolerance: f64,
) -> Vec<ComparisonRow> {
    /// Part d'échecs en plus qui compte comme une régression.
    const POINTS: f64 = 0.001;
    let errors = |r: &RequestReport| {
        if r.requests == 0.0 {
            0.0
        } else {
            r.errors / r.requests
        }
    };
    [
        ("rps", before.rps, after.rps),
        ("p50", before.latency.p50, after.latency.p50),
        ("p90", before.latency.p90, after.latency.p90),
        ("p99", before.latency.p99, after.latency.p99),
        ("errorRate", errors(before), errors(after)),
    ]
    .into_iter()
    .map(|(metric, before, after)| {
        let change = (before > 0.0).then_some((after - before) / before);
        let regression = match metric {
            "errorRate" => after - before > POINTS,
            "rps" => change.is_some_and(|change| change < -tolerance),
            _ => change.is_some_and(|change| change > tolerance),
        };
        ComparisonRow {
            request: name.map(str::to_owned),
            metric: metric.into(),
            before,
            after,
            change,
            regression,
        }
    })
    .collect()
}

/// Valeur d'une mesure, avec son unité.
pub fn measure(metric: &str, value: f64) -> String {
    match metric {
        "errorRate" => format!("{:.2} %", value * 100.0),
        "rps" => format!("{value:.0}/s"),
        _ => format!("{value:.2} ms"),
    }
}

/// Texte d'un échec : statut HTTP, nom d'un test, ou erreur traduite.
pub fn failure(kind: &str, words: &dyn Words) -> String {
    if kind.bytes().all(|b| b.is_ascii_digit()) {
        return format!("HTTP {kind}");
    }
    match kind.strip_prefix(TEST) {
        Some(test) => test.to_owned(),
        None => words.text(&format!("error-{kind}"), &[]),
    }
}

/// Préfixe d'un échec de test dans `failures`.
pub const TEST: &str = "test:";

#[cfg(test)]
mod tests {
    use super::*;

    pub(crate) fn sample(rps: f64, p99: f64, errors: f64) -> LoadReport {
        LoadReport {
            format: FORMAT,
            id: "R".into(),
            name: "Load <1>".into(),
            scenario: "collection/a.req.yaml".into(),
            label: None,
            started_at: 0.0,
            duration: 1_000.0,
            vus: 5,
            rate: None,
            iterations: 100.0,
            dropped: 0.0,
            total: RequestReport {
                name: String::new(),
                requests: 100.0,
                errors,
                rps,
                bytes: 0.0,
                latency: Latency {
                    p99,
                    p50: 1.0,
                    p90: 2.0,
                    ..Latency::default()
                },
            },
            requests: Vec::new(),
            statuses: BTreeMap::new(),
            failures: BTreeMap::new(),
            timeline: Vec::new(),
            realtime: None,
            breaches: Vec::new(),
            stopped: false,
        }
    }

    #[test]
    fn regressions_go_the_right_way() {
        let before = sample(1_000.0, 10.0, 0.0);
        let worse = LoadComparison::between(&before, &sample(800.0, 12.0, 1.0), 0.1);
        let named: Vec<&str> = worse
            .rows
            .iter()
            .filter(|row| row.regression)
            .map(|row| row.metric.as_str())
            .collect();
        assert_eq!(named, ["rps", "p99", "errorRate"]);
        assert_eq!(worse.regressions, 3);
        // Plus rapide, ou dans la tolérance : rien à signaler.
        assert_eq!(
            LoadComparison::between(&before, &sample(2_000.0, 5.0, 0.0), 0.1).regressions,
            0
        );
        assert_eq!(
            LoadComparison::between(&before, &sample(950.0, 10.5, 0.0), 0.1).regressions,
            0
        );
    }

    #[test]
    fn thresholds_list_what_was_crossed() {
        let limits = LoadThresholds {
            max_error_rate: Some(0.05),
            max_p50_ms: None,
            max_p90_ms: None,
            max_p99_ms: Some(5.0),
            min_rps: Some(500.0),
            extra: uf_model::node::Map::new(),
        };
        let breaches = |report: &LoadReport, limits| -> Vec<String> {
            let found = report.breaches(limits);
            found.into_iter().map(|breach| breach.metric).collect()
        };
        assert_eq!(
            breaches(&sample(400.0, 6.0, 1.0), Some(&limits)),
            ["p99", "rps"]
        );
        // Sans limite, le moindre échec compte.
        assert_eq!(breaches(&sample(400.0, 6.0, 1.0), None), ["errorRate"]);
        assert!(breaches(&sample(400.0, 6.0, 0.0), None).is_empty());
    }

    #[test]
    fn a_report_reads_back() {
        let report = sample(1.0, 2.0, 0.0);
        let text = serde_json::to_string(&report).unwrap();
        assert_eq!(LoadReport::parse(&text).unwrap(), report);
        assert_eq!(
            LoadReport::parse("{}").unwrap_err().code,
            "load-report-invalid"
        );
    }
}
