//! Rythme d'une campagne : utilisateurs virtuels ou départs voulus à un instant.

use std::time::Duration;

use uf_model::CoreError;
use uf_model::load::LoadTest;

/// Durée sans palier, ni durée, ni nombre de passages.
const DEFAULT_SECS: f64 = 10.0;
/// Au-delà, la machine cède avant le serveur.
const MAX_VUS: u32 = 20_000;

/// Rythme vérifié d'un [`LoadTest`].
#[derive(Debug, Clone, PartialEq)]
pub struct Plan {
    vus: u32,
    /// Requêtes par seconde ; présent : arrivée ouverte.
    rate: Option<f64>,
    /// `(durée, cible)` en secondes ; la cible compte des utilisateurs, ou des
    /// requêtes par seconde quand `rate` est présent.
    stages: Vec<(f64, f64)>,
    /// Durée totale ; `None` : seul `iterations` arrête la campagne.
    duration: Option<f64>,
    iterations: Option<u64>,
    threads: Option<u32>,
}

fn invalid(field: &str) -> CoreError {
    CoreError::new("load-invalid").arg("field", field)
}

impl Plan {
    pub fn new(test: &LoadTest) -> Result<Self, CoreError> {
        let positive = |value: f64| value.is_finite() && value > 0.0;
        if !(1..=MAX_VUS).contains(&test.vus) {
            return Err(invalid("vus"));
        }
        if test.rate.is_some_and(|rate| !positive(rate)) {
            return Err(invalid("rate"));
        }
        if test.duration_secs.is_some_and(|secs| !positive(secs)) {
            return Err(invalid("durationSecs"));
        }
        if test.iterations == Some(0) {
            return Err(invalid("iterations"));
        }
        if test.threads == Some(0) {
            return Err(invalid("threads"));
        }
        for (index, stage) in test.stages.iter().enumerate() {
            let too_many = test.rate.is_none() && stage.target > f64::from(MAX_VUS);
            if !positive(stage.duration_secs)
                || !stage.target.is_finite()
                || stage.target < 0.0
                || too_many
            {
                return Err(invalid(&format!("stages[{index}]")));
            }
        }
        if let Some(limits) = &test.thresholds {
            if limits
                .max_error_rate
                .is_some_and(|rate| !(0.0..=1.0).contains(&rate))
            {
                return Err(invalid("thresholds.maxErrorRate"));
            }
            for (field, value) in [
                ("maxP50Ms", limits.max_p50_ms),
                ("maxP90Ms", limits.max_p90_ms),
                ("maxP99Ms", limits.max_p99_ms),
                ("minRps", limits.min_rps),
            ] {
                if value.is_some_and(|value| !positive(value)) {
                    return Err(invalid(&format!("thresholds.{field}")));
                }
            }
        }
        let stages: Vec<(f64, f64)> = test
            .stages
            .iter()
            .map(|stage| (stage.duration_secs, stage.target))
            .collect();
        let duration = if !stages.is_empty() {
            Some(stages.iter().map(|(secs, _)| secs).sum())
        } else if test.iterations.is_some() {
            test.duration_secs
        } else {
            Some(test.duration_secs.unwrap_or(DEFAULT_SECS))
        };
        Ok(Self {
            vus: test.vus,
            rate: test.rate,
            stages,
            duration,
            iterations: test.iterations,
            threads: test.threads,
        })
    }

    /// Vrai si les départs suivent un débit, sans attendre les réponses.
    pub fn is_open(&self) -> bool {
        self.rate.is_some()
    }

    pub fn duration(&self) -> Option<Duration> {
        self.duration.map(Duration::from_secs_f64)
    }

    pub fn iterations(&self) -> Option<u64> {
        self.iterations
    }

    /// Plus grand nombre d'utilisateurs virtuels de la campagne.
    pub fn peak(&self) -> u32 {
        if self.is_open() {
            return self.vus;
        }
        self.stages
            .iter()
            .fold(self.vus, |peak, (_, target)| peak.max(target.ceil() as u32))
    }

    /// Threads d'envoi HTTP : jamais plus que d'utilisateurs.
    pub fn threads(&self) -> usize {
        let cores = || std::thread::available_parallelism().map_or(1, usize::from);
        let wanted = self.threads.map_or_else(cores, |threads| threads as usize);
        wanted.min(self.peak() as usize)
    }

    /// Utilisateurs virtuels actifs à `at`.
    pub fn vus_at(&self, at: Duration) -> u32 {
        if self.is_open() {
            return self.vus;
        }
        let at = at.as_secs_f64();
        let (mut start, mut from) = (0.0, f64::from(self.vus));
        for &(secs, target) in &self.stages {
            if at < start + secs {
                return (from + (target - from) * (at - start) / secs).round() as u32;
            }
            (start, from) = (start + secs, target);
        }
        from as u32
    }

    /// Requêtes dues entre le début et `at` (intégrale du débit).
    fn requests_due(&self, at: f64) -> f64 {
        let mut rate = self.rate.unwrap_or_default();
        let (mut start, mut due) = (0.0, 0.0);
        for &(secs, target) in &self.stages {
            let inside = (at - start).clamp(0.0, secs);
            let reached = rate + (target - rate) * inside / secs;
            due += (rate + reached) / 2.0 * inside;
            if at < start + secs {
                return due;
            }
            (start, rate) = (start + secs, target);
        }
        due + rate * (at - start).max(0.0)
    }

    /// Passages du scénario (de `steps` requêtes) dus à `at`, en arrivée ouverte.
    /// Le premier part tout de suite.
    pub fn arrivals(&self, at: Duration, steps: usize) -> u64 {
        1 + (self.requests_due(at.as_secs_f64()) / steps.max(1) as f64) as u64
    }

    /// Débit de départ et paliers, pour l'export k6.
    pub(crate) fn rate_and_stages(&self) -> (Option<f64>, &[(f64, f64)]) {
        (self.rate, &self.stages)
    }

    pub(crate) fn vus(&self) -> u32 {
        self.vus
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use uf_model::node::Node;
    use uf_model::record::FromNode;

    fn test(fields: &[(&str, &str)]) -> LoadTest {
        let mut map = uf_model::node::Map::new();
        for (key, value) in [
            ("format", "1"),
            ("id", "L"),
            ("name", "L"),
            ("scenario", "x"),
        ] {
            map.push(key, Node::plain(value));
        }
        for (key, value) in fields {
            map.push(*key, Node::plain(*value));
        }
        LoadTest::from_node(Node::Map(map), "").unwrap()
    }

    fn staged(mut test: LoadTest, stages: &[(f64, f64)]) -> LoadTest {
        test.stages = stages
            .iter()
            .map(|&(duration_secs, target)| uf_model::load::LoadStage {
                duration_secs,
                target,
                extra: uf_model::node::Map::new(),
            })
            .collect();
        test
    }

    #[test]
    fn stages_ramp_from_the_first_value() {
        let plan = Plan::new(&staged(test(&[("vus", "2")]), &[(10.0, 12.0), (10.0, 0.0)])).unwrap();
        let at = |secs| plan.vus_at(Duration::from_secs(secs));
        assert_eq!((at(0), at(5), at(10), at(15), at(30)), (2, 7, 12, 6, 0));
        assert_eq!(plan.peak(), 12);
        assert_eq!(plan.duration(), Some(Duration::from_secs(20)));
    }

    #[test]
    fn arrivals_follow_the_rate_and_its_stages() {
        let steady = Plan::new(&test(&[("rate", "100"), ("vus", "5")])).unwrap();
        assert_eq!(steady.arrivals(Duration::ZERO, 1), 1);
        assert_eq!(steady.arrivals(Duration::from_secs(2), 1), 201);
        // Deux requêtes par passage : moitié moins de départs.
        assert_eq!(steady.arrivals(Duration::from_secs(2), 2), 101);
        // De 0 à 100 req/s en 10 s : la surface du triangle.
        let ramp = Plan::new(&staged(test(&[("rate", "100")]), &[(10.0, 300.0)])).unwrap();
        assert_eq!(ramp.arrivals(Duration::from_secs(10), 1), 2_001);
    }

    #[test]
    fn limits_and_defaults() {
        assert_eq!(
            Plan::new(&test(&[])).unwrap().duration(),
            Some(Duration::from_secs(10))
        );
        assert_eq!(
            Plan::new(&test(&[("iterations", "3")])).unwrap().duration(),
            None
        );
        for (field, value) in [
            ("vus", "0"),
            ("rate", "0"),
            ("iterations", "0"),
            ("durationSecs", "-1"),
        ] {
            let error = Plan::new(&test(&[(field, value)])).unwrap_err();
            assert_eq!(error.code, "load-invalid", "{field}");
        }
    }
}
