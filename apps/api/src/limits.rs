//! Limites des routes publiques et attente après des connexions ratées. Tout est
//! en mémoire : l'adresse d'un visiteur ne va jamais plus loin.

use std::collections::{HashMap, VecDeque};
use std::hash::Hash;
use std::net::{IpAddr, Ipv6Addr, SocketAddr};

use axum::http::HeaderMap;

/// Entrées gardées avant de jeter les périmées.
const SWEEP: usize = 20_000;

/// Adresse du visiteur. `X-Forwarded-For` n'est lu que si la demande vient du
/// serveur web de cette machine, et seul son dernier élément, écrit par lui, compte.
pub fn visitor(peer: SocketAddr, headers: &HeaderMap) -> IpAddr {
    let peer = peer.ip().to_canonical();
    if !peer.is_loopback() {
        return group(peer);
    }
    let forwarded = headers
        .get_all("x-forwarded-for")
        .iter()
        .next_back()
        .and_then(|value| value.to_str().ok())
        .and_then(|text| text.rsplit(',').next())
        .and_then(|text| text.trim().parse::<IpAddr>().ok());
    group(forwarded.map_or(peer, |ip| ip.to_canonical()))
}

/// Un abonné reçoit un bloc IPv6 `/64` entier : il compte pour un.
fn group(ip: IpAddr) -> IpAddr {
    match ip {
        IpAddr::V4(_) => ip,
        IpAddr::V6(v6) => {
            let bits = u128::from(v6) >> 64 << 64;
            IpAddr::V6(Ipv6Addr::from(bits))
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Route {
    Status,
    Challenge,
    Feedback,
    View,
    Download,
    Admin,
}

impl Route {
    /// `(nombre, secondes)` par visiteur, puis pour tout le serveur.
    fn rules(self) -> (&'static [(u32, i64)], (u32, i64)) {
        match self {
            Self::Status => (&[(120, 60)], (6_000, 60)),
            Self::Challenge => (&[(30, 3_600)], (2_000, 3_600)),
            Self::Feedback => (&[(5, 3_600), (20, 86_400)], (200, 3_600)),
            Self::View => (&[(120, 60)], (6_000, 60)),
            Self::Download => (&[(30, 60)], (3_000, 60)),
            Self::Admin => (&[(600, 60)], (3_000, 60)),
        }
    }
}

#[derive(Debug, Clone, Copy)]
struct Window {
    start: i64,
    span: i64,
    count: u32,
}

#[derive(Debug, Default)]
pub struct Limits {
    windows: HashMap<(Route, Option<IpAddr>, i64), Window>,
}

impl Limits {
    /// Compte la demande, ou rend les secondes à attendre sans la compter.
    pub fn check(&mut self, route: Route, ip: IpAddr, now: i64) -> Result<(), u64> {
        if self.windows.len() > SWEEP {
            self.windows.retain(|_, w| now - w.start < w.span);
        }
        let (own, global) = route.rules();
        let rules: Vec<_> = own
            .iter()
            .map(|rule| (Some(ip), *rule))
            .chain([(None, global)])
            .collect();
        let mut wait = 0;
        for (who, (max, span)) in &rules {
            if let Some(w) = self.windows.get(&(route, *who, *span))
                && now - w.start < *span
                && w.count >= *max
            {
                wait = wait.max(w.start + span - now);
            }
        }
        if wait > 0 {
            return Err(wait.unsigned_abs());
        }
        for (who, (_, span)) in rules {
            let fresh = Window {
                start: now,
                span,
                count: 0,
            };
            let w = self.windows.entry((route, who, span)).or_insert(fresh);
            if now - w.start >= span {
                *w = fresh;
            }
            w.count += 1;
        }
        Ok(())
    }
}

/// Échecs sans attente.
const FREE_FAILURES: u32 = 5;
const FIRST_WAIT: i64 = 5;
const OWN_CAP: i64 = 900;
/// Court : l'administrateur n'est jamais tenu longtemps dehors par un attaquant.
const GLOBAL_CAP: i64 = 10;
/// Adresses déjà connectées, que l'attente générale épargne.
const TRUSTED: usize = 8;

#[derive(Debug, Default, Clone, Copy)]
struct Failures {
    count: u32,
    until: i64,
    last: i64,
}

impl Failures {
    fn add(&mut self, now: i64, cap: i64) {
        self.count += 1;
        self.last = now;
        if self.count >= FREE_FAILURES {
            let doubled = FIRST_WAIT << (self.count - FREE_FAILURES).min(20);
            self.until = now + doubled.min(cap);
        }
    }
}

#[derive(Debug, Default)]
pub struct Logins {
    own: HashMap<IpAddr, Failures>,
    global: Failures,
    trusted: VecDeque<IpAddr>,
}

impl Logins {
    /// Secondes à attendre avant un nouvel essai, sans rien dire du compte.
    pub fn check(&self, ip: IpAddr, now: i64) -> Result<(), u64> {
        let own = self.own.get(&ip).map_or(0, |f| f.until - now);
        let global = if self.trusted.contains(&ip) {
            0
        } else {
            self.global.until - now
        };
        match own.max(global) {
            wait if wait > 0 => Err(wait.unsigned_abs()),
            _ => Ok(()),
        }
    }

    pub fn failed(&mut self, ip: IpAddr, now: i64) {
        self.own.retain(|_, f| now - f.last < 86_400);
        if now - self.global.last >= 86_400 {
            self.global = Failures::default();
        }
        self.own.entry(ip).or_default().add(now, OWN_CAP);
        self.global.add(now, GLOBAL_CAP);
    }

    pub fn succeeded(&mut self, ip: IpAddr) {
        self.own.remove(&ip);
        self.global = Failures::default();
        self.trusted.retain(|known| *known != ip);
        self.trusted.push_front(ip);
        self.trusted.truncate(TRUSTED);
    }
}

/// Clés déjà vues, oubliées après un délai : défis employés, téléchargements répétés.
#[derive(Debug)]
pub struct Seen<K> {
    keys: HashMap<K, i64>,
    span: i64,
}

impl<K: Hash + Eq> Seen<K> {
    pub fn new(span: i64) -> Self {
        Self {
            keys: HashMap::new(),
            span,
        }
    }

    /// Vrai la première fois.
    pub fn first(&mut self, key: K, now: i64) -> bool {
        if self.keys.len() > SWEEP {
            self.keys.retain(|_, at| now - *at < self.span);
        }
        self.keys
            .insert(key, now)
            .is_none_or(|at| now - at >= self.span)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ip(text: &str) -> IpAddr {
        text.parse().unwrap()
    }

    fn from(peer: &str, forwarded: &[&str]) -> IpAddr {
        let mut headers = HeaderMap::new();
        for value in forwarded {
            headers.append("x-forwarded-for", value.parse().unwrap());
        }
        visitor(peer.parse().unwrap(), &headers)
    }

    #[test]
    fn only_the_local_web_server_names_the_visitor() {
        assert_eq!(from("127.0.0.1:1", &["203.0.113.7"]), ip("203.0.113.7"));
        assert_eq!(
            from("127.0.0.1:1", &["1.1.1.1, 203.0.113.7"]),
            ip("203.0.113.7")
        );
        assert_eq!(from("127.0.0.1:1", &["1.1.1.1", "2.2.2.2"]), ip("2.2.2.2"));
        assert_eq!(from("198.51.100.4:1", &["203.0.113.7"]), ip("198.51.100.4"));
        assert_eq!(from("127.0.0.1:1", &["n'importe quoi"]), ip("127.0.0.1"));
        assert_eq!(
            from("127.0.0.1:1", &["2001:db8:1:2:3:4:5:6"]),
            from("127.0.0.1:1", &["2001:db8:1:2:9::1"])
        );
    }

    #[test]
    fn feedback_is_limited_by_hour_and_by_day() {
        let mut limits = Limits::default();
        let me = ip("203.0.113.7");
        for _ in 0..5 {
            limits.check(Route::Feedback, me, 0).unwrap();
        }
        assert_eq!(limits.check(Route::Feedback, me, 600), Err(3_000));
        limits
            .check(Route::Feedback, ip("203.0.113.8"), 600)
            .unwrap();
        for hour in 1..4 {
            for _ in 0..5 {
                limits.check(Route::Feedback, me, hour * 3_600).unwrap();
            }
        }
        assert_eq!(
            limits.check(Route::Feedback, me, 4 * 3_600),
            Err(86_400 - 4 * 3_600)
        );
        limits.check(Route::Feedback, me, 86_400).unwrap();
    }

    #[test]
    fn failed_logins_wait_longer_and_longer_but_never_forever() {
        let mut logins = Logins::default();
        let (attacker, admin) = (ip("203.0.113.7"), ip("198.51.100.4"));
        logins.succeeded(admin);
        for _ in 0..4 {
            logins.failed(attacker, 0);
        }
        logins.check(attacker, 0).unwrap();
        logins.failed(attacker, 0);
        assert_eq!(logins.check(attacker, 0), Err(5));
        logins.failed(attacker, 5);
        assert_eq!(logins.check(attacker, 5), Err(10));
        for _ in 0..40 {
            logins.failed(attacker, 10);
        }
        assert_eq!(logins.check(attacker, 10), Err(900));
        assert_eq!(logins.check(ip("192.0.2.1"), 10), Err(10));
        logins.check(admin, 10).unwrap();
        logins.check(attacker, 910).unwrap();
    }

    #[test]
    fn a_key_is_first_only_once_in_its_span() {
        let mut seen = Seen::new(10);
        assert!(seen.first(1, 0));
        assert!(!seen.first(1, 9));
        assert!(seen.first(1, 19));
    }
}
