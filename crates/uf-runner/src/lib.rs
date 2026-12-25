//! Boucle de collection portable et injectable (plan 30).
//!
//! `uf-runner` ne connaît ni libcurl ni QuickJS : l'hôte fournit un `Executor`
//! (envoi HTTP + scripts) et reçoit des événements. Seuls des types sérialisables
//! simples traversent cette frontière, ce qui rend le crate portable (wasm).

use std::collections::BTreeMap;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use uf_model::CoreError;

pub mod automation;
pub mod expr;
pub mod extract;
pub mod items;
pub mod output;
pub mod paginate;
pub mod report;
pub mod validate;

pub type ItemId = String;

/// Données d'une itération (ligne CSV ou objet JSON aplati en textes).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct DataRow(pub BTreeMap<String, String>);

/// Jeu de données CSV ou JSON.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum DataSet {
    Csv {
        columns: Vec<String>,
        rows: Vec<DataRow>,
    },
    Json(Vec<DataRow>),
}

impl DataSet {
    pub fn csv(text: &str) -> Result<Self, String> {
        let mut reader = csv::ReaderBuilder::new()
            .has_headers(true)
            .flexible(true)
            .from_reader(text.as_bytes());
        let columns = reader
            .headers()
            .map_err(|error| error.to_string())?
            .iter()
            .map(str::to_owned)
            .collect::<Vec<_>>();
        let mut rows = Vec::new();
        for record in reader.records() {
            let record = record.map_err(|error| error.to_string())?;
            let mut row = BTreeMap::new();
            for (index, column) in columns.iter().enumerate() {
                row.insert(
                    column.clone(),
                    record.get(index).unwrap_or_default().to_owned(),
                );
            }
            rows.push(DataRow(row));
        }
        Ok(Self::Csv { columns, rows })
    }

    /// Tableau d'objets JSON ; les valeurs scalaires deviennent des textes, les
    /// objets/tableaux sont sérialisés en JSON compact.
    pub fn json(text: &str) -> Result<Self, String> {
        let value: serde_json::Value = serde_json::from_str(text).map_err(|e| e.to_string())?;
        let array = value
            .as_array()
            .ok_or_else(|| "tableau JSON attendu".to_owned())?;
        let rows = array
            .iter()
            .map(|item| {
                let object = item
                    .as_object()
                    .ok_or_else(|| "objet JSON attendu".to_owned())?;
                Ok(DataRow(
                    object
                        .iter()
                        .map(|(key, value)| {
                            let text = match value {
                                serde_json::Value::String(text) => text.clone(),
                                other => other.to_string(),
                            };
                            (key.clone(), text)
                        })
                        .collect(),
                ))
            })
            .collect::<Result<Vec<_>, String>>()?;
        Ok(Self::Json(rows))
    }

    pub fn rows(&self) -> &[DataRow] {
        match self {
            Self::Csv { rows, .. } | Self::Json(rows) => rows,
        }
    }

    pub fn row(&self, iteration: u32) -> DataRow {
        let rows = self.rows();
        if rows.is_empty() {
            DataRow::default()
        } else {
            rows[iteration as usize % rows.len()].clone()
        }
    }
}

/// Un élément de la collection dans l'ordre du plan d'exécution.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlanItem {
    pub id: ItemId,
    pub name: String,
    /// Brouillon de requête propre au runner (JSON libre interprété par l'hôte).
    #[serde(default)]
    pub request: serde_json::Value,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RunPlan {
    pub items: Vec<PlanItem>,
    pub iterations: u32,
    pub data: Option<DataSet>,
    pub delay_ms: u64,
    pub persist_variables: bool,
    /// Arrêt après le premier échec (test ou erreur).
    pub bail: bool,
    pub environment: Option<String>,
}

impl RunPlan {
    pub fn new(items: Vec<PlanItem>) -> Self {
        Self {
            items,
            iterations: 1,
            data: None,
            delay_ms: 0,
            persist_variables: false,
            bail: false,
            environment: None,
        }
    }
}

/// Contexte remis à l'exécuteur pour chaque envoi.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ItemContext {
    pub iteration: u32,
    pub iteration_count: u32,
    pub data: DataRow,
    pub environment: Option<String>,
    pub persist_variables: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct RunnerTest {
    pub name: String,
    pub passed: bool,
    #[serde(default)]
    pub skipped: bool,
    pub error: Option<String>,
}

/// Résultat que l'hôte rend pour un élément.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ItemOutcome {
    #[serde(default)]
    pub tests: Vec<RunnerTest>,
    #[serde(default)]
    pub skip: bool,
    /// `setNextRequest` : un nom/id, ou `Some(None)` pour arrêter l'itération.
    #[serde(default)]
    pub next_request: Option<Option<String>>,
    #[serde(default)]
    pub error: Option<CoreError>,
    /// Statut et durée de la réponse ; absents si elle n'est pas arrivée.
    #[serde(default)]
    pub status: Option<u16>,
    #[serde(default)]
    pub duration_ms: Option<f64>,
}

impl ItemOutcome {
    pub fn ok() -> Self {
        Self::default()
    }

    pub fn passed(&self) -> bool {
        self.error.is_none() && self.tests.iter().all(|test| test.passed || test.skipped)
    }
}

/// Exécuteur injecté : l'hôte envoie la requête, lance ses scripts et rend les tests.
pub trait Executor {
    fn run(&self, item: &PlanItem, context: &ItemContext) -> ItemOutcome;
    /// Délai entre deux requêtes ; le runner par défaut attend réellement.
    fn sleep(&self, duration: Duration) {
        std::thread::sleep(duration);
    }
    /// Annulation demandée : la boucle s'arrête avant l'élément suivant.
    fn cancelled(&self) -> bool {
        false
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct ItemResult {
    pub iteration: u32,
    pub index: u32,
    pub id: ItemId,
    pub name: String,
    pub skipped: bool,
    pub tests: Vec<RunnerTest>,
    pub error: Option<CoreError>,
    pub status: Option<u16>,
    pub duration_ms: Option<f64>,
}

impl ItemResult {
    pub fn passed(&self) -> bool {
        self.error.is_none() && self.tests.iter().all(|test| test.passed || test.skipped)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct IterationSummary {
    pub iteration: u32,
    pub passed: u32,
    pub failed: u32,
    pub skipped: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct RunSummary {
    pub iterations: u32,
    pub requests: u32,
    pub passed: u32,
    pub failed: u32,
    pub skipped: u32,
    pub tests: u32,
    pub failed_tests: u32,
    pub stopped: bool,
}

/// Événements en flux, utilisables par une UI ou un CLI.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "event", rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub enum RunEvent {
    Started {
        iterations: u32,
        items: u32,
    },
    ItemStarted {
        iteration: u32,
        index: u32,
        id: ItemId,
        name: String,
    },
    ItemDone {
        iteration: u32,
        index: u32,
        result: ItemResult,
    },
    IterationDone(IterationSummary),
    Finished(RunSummary),
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct RunReport {
    pub results: Vec<ItemResult>,
    pub iterations: Vec<IterationSummary>,
    pub summary: RunSummary,
}

fn next_index(items: &[PlanItem], target: &str, current: usize) -> Option<usize> {
    items
        .iter()
        .position(|item| item.id == target || item.name == target)
        .or(Some(current + 1))
}

/// Exécute le plan et renvoie les événements + le rapport. Le callback reçoit
/// chaque événement avant que la fonction ne rende la main.
pub fn run(
    plan: &RunPlan,
    executor: &dyn Executor,
    mut on_event: impl FnMut(&RunEvent),
) -> RunReport {
    let iterations = plan.iterations.max(1);
    let mut results = Vec::new();
    let mut iteration_summaries = Vec::new();
    let mut summary = RunSummary {
        iterations: 0,
        requests: 0,
        passed: 0,
        failed: 0,
        skipped: 0,
        tests: 0,
        failed_tests: 0,
        stopped: false,
    };
    on_event(&RunEvent::Started {
        iterations,
        items: plan.items.len() as u32,
    });
    'outer: for iteration in 0..iterations {
        let mut summary_iteration = IterationSummary {
            iteration,
            passed: 0,
            failed: 0,
            skipped: 0,
        };
        let context = ItemContext {
            iteration,
            iteration_count: iterations,
            data: plan
                .data
                .as_ref()
                .map_or_else(DataRow::default, |data| data.row(iteration)),
            environment: plan.environment.clone(),
            persist_variables: plan.persist_variables,
        };
        let mut index = 0usize;
        let mut previous_done = false;
        while index < plan.items.len() {
            if executor.cancelled() {
                summary.stopped = true;
                break 'outer;
            }
            let item = &plan.items[index];
            if previous_done && plan.delay_ms > 0 {
                executor.sleep(Duration::from_millis(plan.delay_ms));
            }
            on_event(&RunEvent::ItemStarted {
                iteration,
                index: index as u32,
                id: item.id.clone(),
                name: item.name.clone(),
            });
            let outcome = executor.run(item, &context);
            let result = ItemResult {
                iteration,
                index: index as u32,
                id: item.id.clone(),
                name: item.name.clone(),
                skipped: outcome.skip,
                tests: outcome.tests.clone(),
                error: outcome.error.clone(),
                status: outcome.status,
                duration_ms: outcome.duration_ms,
            };
            let passed = result.passed();
            summary.requests += 1;
            summary.tests += result.tests.len() as u32;
            summary.failed_tests += result
                .tests
                .iter()
                .filter(|test| !test.passed && !test.skipped)
                .count() as u32;
            if outcome.skip {
                summary_iteration.skipped += 1;
                summary.skipped += 1;
            } else if passed {
                summary_iteration.passed += 1;
                summary.passed += 1;
            } else {
                summary_iteration.failed += 1;
                summary.failed += 1;
            }
            on_event(&RunEvent::ItemDone {
                iteration,
                index: index as u32,
                result: result.clone(),
            });
            results.push(result);
            previous_done = true;
            if plan.bail && !passed && !outcome.skip {
                summary.stopped = true;
                break 'outer;
            }
            if outcome.skip {
                index += 1;
                continue;
            }
            match outcome.next_request {
                Some(Some(target)) => {
                    if let Some(found) = items_index(&plan.items, &target) {
                        index = found;
                    } else {
                        index = next_index(&plan.items, &target, index).unwrap_or(plan.items.len());
                    }
                }
                Some(None) => break,
                None => index += 1,
            }
        }
        summary.iterations += 1;
        on_event(&RunEvent::IterationDone(summary_iteration.clone()));
        iteration_summaries.push(summary_iteration);
    }
    on_event(&RunEvent::Finished(summary.clone()));
    RunReport {
        results,
        iterations: iteration_summaries,
        summary,
    }
}

fn items_index(items: &[PlanItem], target: &str) -> Option<usize> {
    items
        .iter()
        .position(|item| item.id == target || item.name == target)
}

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};
    use std::collections::HashMap;

    use super::*;

    struct Fake {
        outcomes: HashMap<String, ItemOutcome>,
        seen: RefCell<Vec<(String, u32, Option<String>)>>,
    }

    impl Fake {
        fn new(outcomes: &[(&str, ItemOutcome)]) -> Self {
            Self {
                outcomes: outcomes
                    .iter()
                    .map(|(id, out)| ((*id).to_owned(), out.clone()))
                    .collect(),
                seen: RefCell::new(Vec::new()),
            }
        }
    }

    /// Textes bruts : la crate n'a pas de traductions.
    struct Bare;

    impl report::Words for Bare {
        fn text(&self, id: &str, args: &[(&str, u32)]) -> String {
            args.iter().fold(id.to_owned(), |text, (name, value)| {
                format!("{text} {name}={value}")
            })
        }
        fn error(&self, error: &CoreError) -> String {
            error.to_string()
        }
    }

    impl Executor for Fake {
        fn run(&self, item: &PlanItem, context: &ItemContext) -> ItemOutcome {
            self.seen.borrow_mut().push((
                item.id.clone(),
                context.iteration,
                context.data.0.get("name").cloned(),
            ));
            self.outcomes.get(&item.id).cloned().unwrap_or_default()
        }
    }

    fn items(ids: &[&str]) -> Vec<PlanItem> {
        ids.iter()
            .map(|id| PlanItem {
                id: (*id).to_owned(),
                name: (*id).to_owned(),
                request: serde_json::Value::Null,
            })
            .collect()
    }

    fn tests(name: &str, passed: bool) -> ItemOutcome {
        ItemOutcome {
            tests: vec![RunnerTest {
                name: name.into(),
                passed,
                skipped: false,
                error: (!passed).then(|| "boom".into()),
            }],
            ..ItemOutcome::default()
        }
    }

    #[test]
    fn set_next_request_jumps_skips_and_stops() {
        let mut a = tests("a", true);
        a.next_request = Some(Some("C".into()));
        let mut b = ItemOutcome::ok();
        b.skip = true;
        let mut c = tests("c", true);
        c.next_request = Some(None);
        let fake = Fake::new(&[("A", a), ("B", b), ("C", c), ("D", tests("d", true))]);
        let plan = RunPlan::new(items(&["A", "B", "C", "D"]));
        let mut events = 0;
        let report = run(&plan, &fake, |_| events += 1);
        assert_eq!(
            report
                .results
                .iter()
                .map(|r| r.name.as_str())
                .collect::<Vec<_>>(),
            ["A", "C"]
        );
        assert_eq!(report.summary.passed, 2);
        assert!(events > 5);

        let skip_fake = Fake::new(&[(
            "A",
            ItemOutcome {
                skip: true,
                ..ItemOutcome::default()
            },
        )]);
        let report = run(&RunPlan::new(items(&["A", "B"])), &skip_fake, |_| {});
        assert_eq!(report.summary.skipped, 1);
        assert_eq!(report.results.len(), 2);
    }

    #[test]
    fn csv_and_json_data_feed_each_iteration() {
        let csv = DataSet::csv("name,age\nAda,36\nBob,40\n").unwrap();
        assert_eq!(csv.row(2).0["name"], "Ada");
        let json = DataSet::json(r#"[{"name":"Ada","age":36},{"name":"Bob","age":40}]"#).unwrap();
        assert_eq!(json.row(1).0["age"], "40");
        assert!(DataSet::json(r#"{"name":"Ada"}"#).is_err());

        let fake = Fake::new(&[]);
        let mut plan = RunPlan::new(items(&["A"]));
        plan.iterations = 2;
        plan.data = Some(csv);
        let report = run(&plan, &fake, |_| {});
        assert_eq!(report.summary.requests, 2);
        assert_eq!(report.summary.iterations, 2);
        assert_eq!(fake.seen.borrow()[0], ("A".into(), 0, Some("Ada".into())));
        assert_eq!(fake.seen.borrow()[1], ("A".into(), 1, Some("Bob".into())));
    }

    #[test]
    fn bail_stops_at_first_failed_test() {
        let fake = Fake::new(&[
            ("A", tests("ok", true)),
            ("B", tests("bad", false)),
            ("C", tests("never", true)),
        ]);
        let mut plan = RunPlan::new(items(&["A", "B", "C"]));
        plan.bail = true;
        let report = run(&plan, &fake, |_| {});
        assert_eq!(report.results.len(), 2);
        assert!(report.summary.stopped);
        assert_eq!(report.summary.failed, 1);
        assert_eq!(report.summary.failed_tests, 1);
    }

    #[test]
    fn cancellation_stops_before_the_next_item() {
        struct Cancelling(Cell<u32>);
        impl Executor for Cancelling {
            fn run(&self, _item: &PlanItem, _context: &ItemContext) -> ItemOutcome {
                self.0.set(self.0.get() + 1);
                ItemOutcome::ok()
            }
            fn cancelled(&self) -> bool {
                self.0.get() >= 2
            }
        }
        let executor = Cancelling(Cell::new(0));
        let mut plan = RunPlan::new(items(&["A", "B", "C"]));
        plan.iterations = 3;
        let report = run(&plan, &executor, |_| {});
        assert_eq!(report.results.len(), 2);
        assert!(report.summary.stopped);
        assert_eq!(report.summary.iterations, 0);
    }

    #[test]
    fn all_reporters_include_results_and_junit_is_well_formed() {
        let fake = Fake::new(&[
            ("A", tests("<ok & good>", true)),
            ("B", tests("bad <x>", false)),
        ]);
        let report = run(&RunPlan::new(items(&["A", "B"])), &fake, |_| {});
        assert!(report::cli(&report, &Bare).contains("report-summary requests=2"));
        assert!(report::json(&report).unwrap().contains("failedTests"));
        let junit = report::junit(&report, &Bare);
        assert!(junit.starts_with("<?xml"));
        assert!(junit.contains("tests=\"2\" failures=\"1\""));
        assert!(junit.contains("&lt;ok &amp; good&gt;"));
        assert!(junit.contains("<failure message=\"boom\">boom</failure>"));
        let html = report::html(&report, &Bare);
        assert!(html.contains("<!doctype html>"));
        assert!(html.contains("<tr class=\"fail\">"));
        assert!(!html.contains("http://") && !html.contains("https://"));
    }

    /// GitLab confond deux cas de même suite, classe et nom ; l'action GitHub coupe
    /// la classe à son dernier point et lit le fichier dans `file`.
    #[test]
    fn junit_cases_stay_distinct_and_name_their_file() {
        let fake = Fake::new(&[("collection/a.req.yaml", tests("ok", true))]);
        let mut plan = RunPlan::new(items(&["collection/a.req.yaml"]));
        plan.iterations = 2;
        let junit = report::junit(&run(&plan, &fake, |_| {}), &Bare);
        assert_eq!(junit.matches(" [1]\"").count(), 1, "{junit}");
        assert_eq!(junit.matches(" [2]\"").count(), 1, "{junit}");
        let case = "classname=\"collection/a\" name=\"ok\" file=\"collection/a.req.yaml\"";
        assert_eq!(junit.matches(case).count(), 2, "{junit}");
    }

    /// Une erreur (script, réseau) compte même si les tests d'avant sont verts.
    #[test]
    fn an_error_after_passed_tests_fails_every_report() {
        let outcome = ItemOutcome {
            error: Some(CoreError::new("script\u{1b}")),
            ..tests("ok", true)
        };
        let fake = Fake::new(&[("A", outcome)]);
        let report = run(&RunPlan::new(items(&["A"])), &fake, |_| {});
        assert_eq!(report.summary.failed, 1);
        let junit = report::junit(&report, &Bare);
        assert!(junit.contains("tests=\"2\" failures=\"1\""), "{junit}");
        assert!(!junit.contains('\u{1b}'));
        assert!(report::cli(&report, &Bare).starts_with('✗'));
    }
}
