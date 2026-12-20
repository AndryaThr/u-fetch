//! Noms de fichiers et de dossiers dérivés d'un nom affiché.

/// Longueur maximale d'un slug.
pub const MAX_LEN: usize = 64;

/// Translittération simple des lettres latines accentuées.
fn ascii(c: char) -> Option<&'static str> {
    Some(match c {
        'à' | 'á' | 'â' | 'ã' | 'ä' | 'å' | 'ā' | 'ą' => "a",
        'ç' | 'ć' | 'č' => "c",
        'ď' | 'đ' => "d",
        'è' | 'é' | 'ê' | 'ë' | 'ē' | 'ę' | 'ě' => "e",
        'ì' | 'í' | 'î' | 'ï' | 'ī' => "i",
        'ł' => "l",
        'ñ' | 'ń' | 'ň' => "n",
        'ò' | 'ó' | 'ô' | 'õ' | 'ö' | 'ø' | 'ō' => "o",
        'ř' => "r",
        'ś' | 'š' => "s",
        'ť' => "t",
        'ù' | 'ú' | 'û' | 'ü' | 'ū' | 'ů' => "u",
        'ý' | 'ÿ' => "y",
        'ź' | 'ż' | 'ž' => "z",
        'æ' => "ae",
        'œ' => "oe",
        'ß' => "ss",
        _ => return None,
    })
}

/// Minuscules ASCII, chiffres et `-` ; au plus [`MAX_LEN`] caractères ; jamais vide.
pub fn slugify(name: &str) -> String {
    let mut out = String::new();
    for c in name.chars().flat_map(char::to_lowercase) {
        if c.is_ascii_alphanumeric() {
            out.push(c);
        } else if let Some(s) = ascii(c) {
            out.push_str(s);
        } else if !out.is_empty() && !out.ends_with('-') {
            out.push('-');
        }
        if out.len() >= MAX_LEN {
            break;
        }
    }
    out.truncate(MAX_LEN);
    let out = out.trim_end_matches('-');
    if out.is_empty() {
        "untitled".to_owned()
    } else {
        out.to_owned()
    }
}

/// `base`, ou `base-2`, `base-3`… le premier que `taken` refuse.
pub fn unique(base: &str, taken: impl Fn(&str) -> bool) -> String {
    if !taken(base) {
        return base.to_owned();
    }
    (2..)
        .map(|n| {
            let suffix = format!("-{n}");
            let stem = &base[..base.len().min(MAX_LEN - suffix.len())];
            format!("{}{suffix}", stem.trim_end_matches('-'))
        })
        .find(|candidate| !taken(candidate))
        .expect("suite infinie")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slugifies_names() {
        assert_eq!(slugify("Mon API Été"), "mon-api-ete");
        assert_eq!(slugify("  --Hello,  World!-- "), "hello-world");
        assert_eq!(slugify("Œuvre & Straße"), "oeuvre-strasse");
        assert_eq!(slugify("日本"), "untitled");
        assert_eq!(slugify(""), "untitled");
        assert_eq!(slugify(&"a".repeat(100)).len(), MAX_LEN);
        assert_eq!(slugify(&format!("{} b", "a".repeat(63))), "a".repeat(63));
    }

    #[test]
    fn avoids_collisions() {
        let taken = ["api", "api-2"];
        assert_eq!(unique("api", |s| taken.contains(&s)), "api-3");
        assert_eq!(unique("web", |s| taken.contains(&s)), "web");
        let long = "a".repeat(MAX_LEN);
        let next = unique(&long, |s| s == long);
        assert_eq!(next.len(), MAX_LEN);
        assert!(next.ends_with("-2"));
    }
}
