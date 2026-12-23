use uf_vars::dynamic::{NAMES, Rng, generate, is_dynamic};
use uf_vars::{Resolver, Scope, ScopeKind};

#[test]
fn every_postman_dynamic_name_has_a_generator() {
    assert_eq!(NAMES.len(), 118);
    let mut rng = Rng::new(42);
    for name in NAMES.iter().copied() {
        assert!(is_dynamic(name), "{name}");
        let value = generate(name, &mut rng).unwrap_or_else(|| panic!("{name} sans générateur"));
        assert!(!value.is_empty(), "{name} vide");
        assert!(!value.contains("{{"), "{name} laisse un jeton : {value}");
    }
    assert!(generate("$inconnu", &mut rng).is_none());
}

#[test]
fn generator_is_deterministic_and_advances() {
    let mut a = Rng::new(7);
    let mut b = Rng::new(7);
    for name in NAMES.iter().copied() {
        let first = generate(name, &mut a).unwrap();
        let second = generate(name, &mut b).unwrap();
        if name != "$timestamp" && name != "$isoTimestamp" {
            assert_eq!(first, second, "{name}");
        }
    }
    let mut rng = Rng::new(9);
    assert_ne!(
        generate("$randomUUID", &mut rng),
        generate("$randomUUID", &mut rng)
    );
}

#[test]
fn selected_dynamic_values_have_the_expected_format() {
    let mut rng = Rng::new(123);
    let mut get = |name: &str| generate(name, &mut rng).unwrap();
    assert!(matches!(get("$randomBoolean").as_str(), "true" | "false"));
    let uuid = get("$randomUUID");
    assert_eq!(uuid.len(), 36);
    assert_eq!(uuid.as_bytes()[14], b'4');
    assert!(get("$randomHexColor").starts_with('#'));
    assert_eq!(get("$randomHexColor").len(), 7);
    assert!(get("$randomIP").split('.').count() == 4);
    assert_eq!(get("$randomIPV6").split(':').count(), 8);
    assert_eq!(get("$randomMACAddress").split(':').count(), 6);
    assert!((0..=1000).contains(&get("$randomInt").parse::<i64>().unwrap()));
    assert_eq!(get("$randomAlphaNumeric").chars().count(), 1);
    assert!(get("$randomLatitude").parse::<f64>().unwrap().abs() <= 90.0);
    assert!(get("$randomLongitude").parse::<f64>().unwrap().abs() <= 180.0);
    assert!(get("$randomImageDataUri").starts_with("data:image/svg+xml;charset=UTF-8,"));
    assert!(
        get("$randomCreditCardMask")
            .chars()
            .all(|c| c.is_ascii_digit())
    );
    assert!(get("$randomDateFuture").contains("GMT+0000 (UTC)"));
    assert!(get("$isoTimestamp").ends_with('Z'));
    assert!(get("$timestamp").parse::<u64>().is_ok());
    assert!(get("$randomProtocol").len() >= 4);
}

#[test]
fn bounded_random_integers_stay_in_range() {
    let mut rng = Rng::new(3);
    let mut seen = std::collections::BTreeSet::new();
    for _ in 0..200 {
        seen.insert(generate("$randomInt -1 3", &mut rng).unwrap());
    }
    let seen: Vec<&str> = seen.iter().map(String::as_str).collect();
    // Borne haute exclue, comme dans les fichiers `.http`.
    assert_eq!(seen, ["-1", "0", "1", "2"]);
    for bad in [
        "$randomInt 3 3",
        "$randomInt 1",
        "$randomInt a b",
        "$randomInt 1 2 3",
    ] {
        assert!(!is_dynamic(bad), "{bad}");
        assert!(generate(bad, &mut rng).is_none(), "{bad}");
    }
}

#[test]
fn resolver_generates_dynamic_tokens_and_reports_them() {
    let resolver = Resolver::with_seed(vec![Scope::new(ScopeKind::Global, "globals")], 5);
    let rendered = resolver
        .render("{{$guid}}/{{$randomInt}}/{{$inconnu}}")
        .unwrap();
    assert_eq!(rendered.refs.len(), 3);
    assert_eq!(
        rendered.refs[0].resolved.as_ref().unwrap().scope,
        ScopeKind::Dynamic
    );
    assert!(rendered.refs[2].resolved.is_none());
    assert!(rendered.text.ends_with("/{{$inconnu}}"));
    // Deux rendus successifs avancent le générateur.
    let one = resolver.render("{{$randomUUID}}").unwrap().text;
    let two = resolver.render("{{$randomUUID}}").unwrap().text;
    assert_ne!(one, two);
}

#[test]
fn a_variable_value_can_contain_dynamic_tokens() {
    let resolver = Resolver::with_seed(
        vec![Scope::new(ScopeKind::Environment, "staging").with("stamp", "{{$timestamp}}")],
        5,
    );
    let rendered = resolver.render("t={{stamp}}").unwrap();
    assert!(rendered.text.starts_with("t="));
    assert!(rendered.text[2..].parse::<u64>().is_ok());
}
