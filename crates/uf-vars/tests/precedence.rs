use uf_vars::{Resolver, Scope, ScopeKind, Value, ci_scope, cli_scope};

fn scope(kind: ScopeKind, name: &str, pairs: &[(&str, &str)]) -> Scope {
    let mut scope = Scope::new(kind, name);
    for (name, value) in pairs {
        scope = scope.with(*name, *value);
    }
    scope
}

/// Corpus de priorité : les attendus suivent l'ordre Postman
/// global < collection < environment < data < local.
#[test]
fn precedence_matches_postman() {
    let scopes = vec![
        scope(
            ScopeKind::Global,
            "globals",
            &[("baseUrl", "https://global"), ("onlyGlobal", "G")],
        ),
        scope(
            ScopeKind::Collection,
            "Shop",
            &[("baseUrl", "https://collection"), ("collectionOnly", "C")],
        ),
        scope(
            ScopeKind::Environment,
            "staging",
            &[("baseUrl", "https://environment"), ("environmentOnly", "E")],
        ),
        scope(
            ScopeKind::Data,
            "iteration",
            &[("baseUrl", "https://data"), ("dataOnly", "D")],
        ),
        scope(
            ScopeKind::Local,
            "script",
            &[("baseUrl", "https://local"), ("localOnly", "L")],
        ),
    ];
    let resolver = Resolver::with_seed(scopes, 1);
    let cases = [
        ("onlyGlobal", "G", ScopeKind::Global),
        ("collectionOnly", "C", ScopeKind::Collection),
        ("environmentOnly", "E", ScopeKind::Environment),
        ("dataOnly", "D", ScopeKind::Data),
        ("localOnly", "L", ScopeKind::Local),
        ("baseUrl", "https://local", ScopeKind::Local),
    ];
    for (name, value, from) in cases {
        let resolved = resolver
            .resolve(name)
            .unwrap_or_else(|| panic!("{name} absent"));
        assert_eq!(resolved.value, value, "{name}");
        assert_eq!(resolved.scope, from, "{name}");
    }
    let mut dropped: Vec<ScopeKind> = Vec::new();
    for (drop, expected) in [
        (ScopeKind::Local, "https://data"),
        (ScopeKind::Data, "https://environment"),
        (ScopeKind::Environment, "https://collection"),
        (ScopeKind::Collection, "https://global"),
    ] {
        dropped.push(drop);
        let fewer: Vec<Scope> = resolver
            .scopes()
            .iter()
            .filter(|scope| !dropped.contains(&scope.kind))
            .cloned()
            .collect();
        assert_eq!(
            Resolver::with_seed(fewer, 1)
                .resolve("baseUrl")
                .unwrap()
                .value,
            expected
        );
    }
}

#[test]
fn order_of_input_scopes_does_not_matter_and_later_scope_wins() {
    let resolver = Resolver::with_seed(
        vec![
            scope(ScopeKind::Environment, "prod", &[("x", "env")]),
            scope(ScopeKind::Global, "globals", &[("x", "global")]),
            scope(ScopeKind::Collection, "root", &[("x", "root")]),
            scope(ScopeKind::Collection, "users", &[("x", "users")]),
        ],
        1,
    );
    let resolved = resolver.resolve("x").unwrap();
    assert_eq!(resolved.value, "env");
    assert_eq!(resolved.scope, ScopeKind::Environment);
    // À portée égale, la dernière portée fournie (la plus proche du dossier) gagne.
    let same_kind = Resolver::with_seed(
        vec![
            scope(ScopeKind::Collection, "root", &[("x", "root")]),
            scope(ScopeKind::Collection, "users", &[("x", "users")]),
        ],
        1,
    );
    assert_eq!(same_kind.resolve("x").unwrap().scope_name, "users");
}

#[test]
fn renders_templates_and_records_spans_and_provenance() {
    let resolver = Resolver::with_seed(
        vec![scope(
            ScopeKind::Environment,
            "staging",
            &[("baseUrl", "https://staging.example"), ("id", "42")],
        )],
        1,
    );
    let template = "{{baseUrl}}/users/{{ id }}?x={{missing}}";
    let rendered = resolver.render(template).unwrap();
    assert_eq!(
        rendered.text,
        "https://staging.example/users/42?x={{missing}}"
    );
    assert_eq!(rendered.refs.len(), 3);
    let first = &rendered.refs[0];
    assert_eq!(first.name, "baseUrl");
    assert_eq!(&template[first.span.start..first.span.end], "{{baseUrl}}");
    assert_eq!(first.resolved.as_ref().unwrap().scope_name, "staging");
    assert_eq!(
        first.resolved.as_ref().unwrap().scope,
        ScopeKind::Environment
    );
    assert_eq!(
        &template[rendered.refs[1].span.start..rendered.refs[1].span.end],
        "{{ id }}"
    );
    assert!(rendered.refs[2].resolved.is_none());
}

#[test]
fn recursion_is_bounded_and_cycles_are_errors() {
    let resolver = Resolver::with_seed(
        vec![scope(
            ScopeKind::Collection,
            "Shop",
            &[
                ("host", "api.example"),
                ("base", "https://{{host}}"),
                ("url", "{{base}}/v1"),
            ],
        )],
        1,
    );
    let rendered = resolver.render("{{url}}/users").unwrap();
    assert_eq!(rendered.text, "https://api.example/v1/users");
    assert_eq!(
        rendered.refs[0].resolved.as_ref().unwrap().value,
        "https://api.example/v1"
    );

    let cycle = Resolver::with_seed(
        vec![scope(
            ScopeKind::Collection,
            "Shop",
            &[("a", "{{b}}"), ("b", "{{a}}")],
        )],
        1,
    );
    assert_eq!(cycle.render("{{a}}").unwrap_err().code, "vars-cycle");
    let itself = Resolver::with_seed(
        vec![scope(ScopeKind::Collection, "Shop", &[("a", "x{{a}}")])],
        1,
    );
    assert_eq!(itself.render("{{a}}").unwrap_err().code, "vars-cycle");
}

#[test]
fn nested_secret_marks_the_outer_value_as_secret() {
    let scopes = vec![
        scope(
            ScopeKind::Environment,
            "staging",
            &[("header", "Bearer {{token}}")],
        ),
        Scope::new(ScopeKind::Local, "secrets").with_secret("token", "s3cret"),
    ];
    let resolver = Resolver::with_seed(scopes, 1);
    let rendered = resolver.render("{{header}}").unwrap();
    assert_eq!(rendered.text, "Bearer s3cret");
    let resolved = rendered.refs[0].resolved.as_ref().unwrap();
    assert!(resolved.secret);
    assert_eq!(resolved.value, "Bearer s3cret");
    assert_eq!(resolved.scope, ScopeKind::Environment);
}

#[test]
fn ci_overrides_are_the_strongest_scope_and_cli_ones_follow_their_kind() {
    let from_ci = ci_scope([
        ("UFETCH_VAR_baseUrl".to_owned(), "https://ci".to_owned()),
        ("OTHER".to_owned(), "ignore".to_owned()),
    ])
    .unwrap();
    assert_eq!(from_ci.kind, ScopeKind::Local);
    let resolver = Resolver::with_seed(
        vec![
            scope(
                ScopeKind::Environment,
                "prod",
                &[("baseUrl", "https://prod")],
            ),
            from_ci,
        ],
        1,
    );
    assert_eq!(resolver.resolve("baseUrl").unwrap().value, "https://ci");

    let kind = ScopeKind::Environment;
    let from_cli = cli_scope(kind, ["a=1", "b=x=y"]).unwrap().unwrap();
    let resolver = Resolver::with_seed(vec![scope(kind, "prod", &[("a", "0")]), from_cli], 1);
    assert_eq!(resolver.resolve("a").unwrap().value, "1");
    assert_eq!(resolver.resolve("b").unwrap().value, "x=y");
    assert_eq!(
        cli_scope(kind, ["sans Egal"]).unwrap_err().code,
        "vars-override-invalid"
    );
    assert!(ci_scope(std::iter::empty::<(String, String)>()).is_none());
}

#[test]
fn an_empty_template_and_literals_are_untouched() {
    let resolver = Resolver::with_seed(vec![], 1);
    let rendered = resolver.render("pas de variable {{ pas fermee").unwrap();
    assert_eq!(rendered.text, "pas de variable {{ pas fermee");
    assert!(rendered.refs.is_empty());
    assert_eq!(resolver.render("{{}}").unwrap().text, "{{}}");
    assert_eq!(resolver.render("{{a}} et {{a}}").unwrap().refs.len(), 2);
    // Les accolades ne débordent pas d'un jeton à l'autre.
    let value = Value::new("x");
    assert_eq!(value.text, "x");
}

#[test]
fn literal_scopes_are_never_expanded() {
    let mut answers = Scope::literal(ScopeKind::Local, "steps").with("steps.a.body", "x {{key}}");
    answers = answers.with("steps.b", "{{steps.a.body}}");
    let resolver = Resolver::new(vec![
        Scope::new(ScopeKind::Environment, "env").with_secret("key", "s3cret"),
        Scope::new(ScopeKind::Local, "with").with("v", "<{{steps.a.body}}>"),
        answers,
    ]);
    for (template, expected) in [
        ("{{steps.a.body}}", "x {{key}}"),
        ("{{v}}", "<x {{key}}>"),
        ("{{steps.b}}", "{{steps.a.body}}"),
        ("{{key}}", "s3cret"),
    ] {
        assert_eq!(resolver.render(template).unwrap().text, expected);
    }
}
