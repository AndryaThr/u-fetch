//! Polices installées sur le système, proposées en plus des polices embarquées (plan 07).

/// Un navigateur ne montre pas les polices installées.
#[cfg(target_os = "wasi")]
pub fn system_fonts() -> Vec<String> {
    Vec::new()
}

/// Familles de polices du système, uniques et triées (sans tenir compte de la casse).
/// Lit les fichiers de police : à appeler hors du thread UI.
#[cfg(not(target_os = "wasi"))]
pub fn system_fonts() -> Vec<String> {
    let mut db = fontdb::Database::new();
    db.load_system_fonts();
    let mut families: Vec<String> = db
        .faces()
        .filter_map(|face| face.families.first().map(|(name, _)| name.clone()))
        .collect();
    families.sort_by_key(|name| name.to_lowercase());
    families.dedup();
    families
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    #[test]
    fn finds_system_fonts_on_windows() {
        let fonts = system_fonts();
        assert!(fonts.iter().any(|f| f == "Segoe UI"), "{fonts:?}");
        assert!(fonts.windows(2).all(|w| w[0] != w[1]));
    }
}
