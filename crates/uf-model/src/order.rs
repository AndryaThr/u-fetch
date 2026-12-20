//! Clés d'ordre par indexation fractionnaire (`a0`, `a0V`, `a1`…).
//!
//! Insérer ou déplacer un élément entre deux autres ne demande qu'une nouvelle
//! clé pour **cet** élément : seul son fichier change. Les clés se comparent
//! comme des chaînes (ordre des octets). Algorithme de D. Greenspan, en base 62.

const DIGITS: &[u8; 62] = b"0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz";
const ZERO: u8 = b'0';
const SMALLEST_INTEGER: &str = "A00000000000000000000000000";

fn digit(c: u8) -> Option<usize> {
    DIGITS.iter().position(|&d| d == c)
}

fn integer_len(head: u8) -> Option<usize> {
    match head {
        b'a'..=b'z' => Some((head - b'a') as usize + 2),
        b'A'..=b'Z' => Some((b'Z' - head) as usize + 2),
        _ => None,
    }
}

/// Vrai si `key` est une clé d'ordre valide.
pub fn is_valid(key: &str) -> bool {
    let bytes = key.as_bytes();
    let Some(&head) = bytes.first() else {
        return false;
    };
    let Some(len) = integer_len(head) else {
        return false;
    };
    key != SMALLEST_INTEGER
        && bytes.len() >= len
        && bytes[1..].iter().all(|&c| digit(c).is_some())
        && !(bytes.len() > len && bytes.last() == Some(&ZERO))
}

fn midpoint(a: &[u8], b: Option<&[u8]>) -> Vec<u8> {
    if let Some(b) = b {
        let mut n = 0;
        while n < b.len() && a.get(n).copied().unwrap_or(ZERO) == b[n] {
            n += 1;
        }
        if n > 0 {
            let mut out = b[..n].to_vec();
            out.extend(midpoint(a.get(n..).unwrap_or(&[]), Some(&b[n..])));
            return out;
        }
    }
    let digit_a = a.first().map_or(0, |&c| digit(c).unwrap_or(0));
    let digit_b = b
        .and_then(|b| b.first())
        .map_or(DIGITS.len(), |&c| digit(c).unwrap_or(0));
    if digit_b - digit_a > 1 {
        vec![DIGITS[(digit_a + digit_b).div_ceil(2)]]
    } else if let Some(b) = b.filter(|b| b.len() > 1) {
        vec![b[0]]
    } else {
        let mut out = vec![DIGITS[digit_a]];
        out.extend(midpoint(a.get(1..).unwrap_or(&[]), None));
        out
    }
}

fn increment(int: &[u8]) -> Option<Vec<u8>> {
    let (head, digits) = (int[0], &int[1..]);
    let mut digits = digits.to_vec();
    for d in digits.iter_mut().rev() {
        let next = digit(*d)? + 1;
        if next < DIGITS.len() {
            *d = DIGITS[next];
            let mut out = vec![head];
            out.extend(digits);
            return Some(out);
        }
        *d = ZERO;
    }
    match head {
        b'Z' => Some(b"a0".to_vec()),
        b'z' => None,
        _ => {
            let head = head + 1;
            if head > b'a' {
                digits.push(ZERO);
            } else {
                digits.pop();
            }
            let mut out = vec![head];
            out.extend(digits);
            Some(out)
        }
    }
}

fn decrement(int: &[u8]) -> Option<Vec<u8>> {
    let (head, digits) = (int[0], &int[1..]);
    let mut digits = digits.to_vec();
    for d in digits.iter_mut().rev() {
        let current = digit(*d)?;
        if current > 0 {
            *d = DIGITS[current - 1];
            let mut out = vec![head];
            out.extend(digits);
            return Some(out);
        }
        *d = b'z';
    }
    match head {
        b'a' => Some(b"Zz".to_vec()),
        b'A' => None,
        _ => {
            let head = head - 1;
            if head < b'Z' {
                digits.push(b'z');
            } else {
                digits.pop();
            }
            let mut out = vec![head];
            out.extend(digits);
            Some(out)
        }
    }
}

fn split(key: &str) -> (&[u8], &[u8]) {
    let bytes = key.as_bytes();
    let len = integer_len(bytes[0]).unwrap_or(1).min(bytes.len());
    bytes.split_at(len)
}

/// Erreur : clés invalides ou `a >= b`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InvalidOrder;

/// Clé strictement comprise entre `a` et `b` (`None` = début ou fin de liste).
pub fn between(a: Option<&str>, b: Option<&str>) -> Result<String, InvalidOrder> {
    if a.is_some_and(|a| !is_valid(a)) || b.is_some_and(|b| !is_valid(b)) {
        return Err(InvalidOrder);
    }
    if let (Some(a), Some(b)) = (a, b)
        && a >= b
    {
        return Err(InvalidOrder);
    }
    let out = match (a, b) {
        (None, None) => b"a0".to_vec(),
        (None, Some(b)) => {
            let (ib, fb) = split(b);
            if ib == SMALLEST_INTEGER.as_bytes() {
                [ib, &midpoint(&[], Some(fb))].concat()
            } else if !fb.is_empty() {
                ib.to_vec()
            } else {
                decrement(ib).ok_or(InvalidOrder)?
            }
        }
        (Some(a), None) => {
            let (ia, fa) = split(a);
            match increment(ia) {
                Some(i) => i,
                None => [ia, &midpoint(fa, None)].concat(),
            }
        }
        (Some(a), Some(b)) => {
            let ((ia, fa), (ib, fb)) = (split(a), split(b));
            if ia == ib {
                [ia, &midpoint(fa, Some(fb))].concat()
            } else {
                match increment(ia) {
                    Some(i) if i.as_slice() < b.as_bytes() => i,
                    _ => [ia, &midpoint(fa, None)].concat(),
                }
            }
        }
    };
    Ok(String::from_utf8(out).expect("chiffres ASCII"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn known_keys() {
        assert_eq!(between(None, None).unwrap(), "a0");
        assert_eq!(between(Some("a0"), None).unwrap(), "a1");
        assert_eq!(between(None, Some("a0")).unwrap(), "Zz");
        assert_eq!(between(Some("a0"), Some("a1")).unwrap(), "a0V");
        assert_eq!(between(Some("a0V"), Some("a1")).unwrap(), "a0l");
        assert_eq!(between(Some("az"), None).unwrap(), "b00");
        assert_eq!(between(Some("a0"), Some("a0V")).unwrap(), "a0G");
    }

    #[test]
    fn rejects_invalid_input() {
        assert_eq!(between(Some("a1"), Some("a0")), Err(InvalidOrder));
        assert_eq!(between(Some("a0"), Some("a0")), Err(InvalidOrder));
        assert_eq!(between(Some("!"), None), Err(InvalidOrder));
        assert_eq!(between(Some("a00"), None), Err(InvalidOrder));
    }

    #[test]
    fn repeated_insertions_stay_ordered() {
        // Toujours au début, toujours à la fin, toujours au milieu.
        let mut keys = vec![between(None, None).unwrap()];
        for _ in 0..200 {
            let first = keys.first().cloned();
            keys.insert(0, between(None, first.as_deref()).unwrap());
            let last = keys.last().cloned();
            keys.push(between(last.as_deref(), None).unwrap());
            let mid = keys.len() / 2;
            let k = between(Some(&keys[mid - 1]), Some(&keys[mid])).unwrap();
            keys.insert(mid, k);
        }
        assert!(keys.windows(2).all(|w| w[0] < w[1]));
        assert!(keys.iter().all(|k| is_valid(k)));
    }
}
