//! Chaos d'un serveur de mock : latence, taux d'erreur, coupure (plan 55).

use std::time::{Duration, SystemTime, UNIX_EPOCH};

use uf_model::mock::MockChaos;
use uf_vars::dynamic::Rng;

/// Résultat du tirage pour une requête.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Roll {
    Pass,
    /// Réponse d'erreur (`errorStatus`).
    Error,
    /// Connexion coupée sans réponse complète.
    Drop,
}

/// Réglages de chaos effectifs (règle, éventuellement globale).
#[derive(Debug, Clone, Default)]
pub struct Chaos {
    pub delay_ms: u32,
    pub delay_min_ms: Option<u32>,
    pub delay_max_ms: Option<u32>,
    pub error_rate: f64,
    pub error_status: u16,
    pub drop_rate: f64,
}

impl Chaos {
    pub fn from_rule(delay_ms: Option<u32>, chaos: Option<&MockChaos>) -> Self {
        let chaos = chaos.cloned().unwrap_or(MockChaos {
            delay_ms: None,
            delay_min_ms: None,
            delay_max_ms: None,
            error_rate: None,
            error_status: None,
            drop_rate: None,
            extra: uf_model::node::Map::new(),
        });
        Self {
            delay_ms: delay_ms
                .unwrap_or(0)
                .saturating_add(chaos.delay_ms.unwrap_or(0)),
            delay_min_ms: chaos.delay_min_ms,
            delay_max_ms: chaos.delay_max_ms,
            error_rate: chaos.error_rate.unwrap_or(0.0).clamp(0.0, 1.0),
            error_status: chaos.error_status.unwrap_or(500),
            drop_rate: chaos.drop_rate.unwrap_or(0.0).clamp(0.0, 1.0),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.delay_ms == 0
            && self.delay_min_ms.is_none()
            && self.delay_max_ms.is_none()
            && self.error_rate == 0.0
            && self.drop_rate == 0.0
    }

    pub fn delay(&self, rng: &mut Rng) -> Duration {
        let mut ms = u64::from(self.delay_ms);
        if let (Some(min), Some(max)) = (self.delay_min_ms, self.delay_max_ms) {
            let (min, max) = if min <= max { (min, max) } else { (max, min) };
            ms += u64::from(min) + rng.next_u64() % (u64::from(max) - u64::from(min) + 1);
        } else if let Some(min) = self.delay_min_ms {
            ms += u64::from(min);
        } else if let Some(max) = self.delay_max_ms {
            ms += u64::from(max);
        }
        Duration::from_millis(ms)
    }

    pub fn roll(&self, rng: &mut Rng) -> Roll {
        if self.drop_rate == 0.0 && self.error_rate == 0.0 {
            return Roll::Pass;
        }
        let draw = (rng.next_u64() >> 11) as f64 / (1u64 << 53) as f64;
        if draw < self.drop_rate {
            Roll::Drop
        } else if draw < self.drop_rate + self.error_rate {
            Roll::Error
        } else {
            Roll::Pass
        }
    }
}

/// Graine sans dépendre d'une crate aléatoire.
pub fn seed() -> u64 {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos() as u64);
    nanos ^ (std::process::id() as u64).rotate_left(32)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn delay_and_rates_are_bounded() {
        let chaos = Chaos {
            delay_ms: 10,
            delay_min_ms: Some(5),
            delay_max_ms: Some(15),
            error_rate: 1.0,
            error_status: 503,
            drop_rate: 0.0,
        };
        let mut rng = Rng::new(3);
        for _ in 0..20 {
            let ms = chaos.delay(&mut rng).as_millis() as u32;
            assert!((15..=25).contains(&ms), "{ms}");
            assert_eq!(chaos.roll(&mut rng), Roll::Error);
        }
        let drop = Chaos {
            error_rate: 0.0,
            drop_rate: 1.0,
            ..chaos
        };
        assert_eq!(drop.roll(&mut rng), Roll::Drop);
        let none = Chaos::default();
        assert_eq!(none.roll(&mut rng), Roll::Pass);
        assert_eq!(none.delay(&mut rng), Duration::ZERO);
    }
}
