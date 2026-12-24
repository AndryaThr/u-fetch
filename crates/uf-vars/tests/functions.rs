use std::sync::Arc;

use uf_model::CoreError;
use uf_vars::{Resolver, Scope, ScopeKind, TemplateFunctions, Value};

#[derive(Debug)]
struct Functions;

impl TemplateFunctions for Functions {
    fn evaluate(&self, name: &str, args: &[String]) -> Option<Result<String, CoreError>> {
        match name {
            "join" => Some(Ok(args.join("+"))),
            "fail" => Some(Err(CoreError::new("plugin-failed"))),
            _ => None,
        }
    }
}

fn resolver() -> Resolver {
    let mut scope = Scope::new(ScopeKind::Global, "globals")
        .with("name", "Ada {{last}}")
        .with("last", "L.")
        .with("call", "<{{fn:join $token end}}>");
    scope
        .vars
        .push(("token".into(), Value::secret("s3cret".to_owned())));
    Resolver::new(vec![scope]).with_functions(Some(Arc::new(Functions)))
}

#[test]
fn calls_receive_text_and_variables() {
    let out = resolver()
        .render(r#"[{{ fn:join a "b c" $name "$name" }}]"#)
        .unwrap();
    assert_eq!(out.text, "[a+b c+Ada L.+$name]");
    assert!(!out.refs[0].resolved.as_ref().unwrap().secret);
}

#[test]
fn a_secret_argument_makes_the_result_secret() {
    let out = resolver().render("{{fn:join $token}}").unwrap();
    assert!(out.refs[0].resolved.as_ref().unwrap().secret);
    // Aussi quand l'appel est dans la valeur d'une variable.
    let out = resolver().render("{{call}}").unwrap();
    assert_eq!(out.text, "<s3cret+end>");
    assert!(out.refs[0].resolved.as_ref().unwrap().secret);
}

#[test]
fn unknown_calls_stay_and_failures_are_reported() {
    for text in ["{{fn:unknown a}}", "{{fn:join $missing}}"] {
        let out = resolver().render(text).unwrap();
        assert_eq!(out.text, text);
        assert!(out.refs[0].resolved.is_none());
    }
    let code = |text: &str| resolver().render(text).unwrap_err().code;
    assert_eq!(code("{{fn:fail}}"), "plugin-failed");
    assert_eq!(code("{{fn:join \"a}}"), "vars-function-invalid");
    // Sans fonctions, rien n'est évalué.
    let out = Resolver::new(Vec::new()).render("{{fn:join a}}").unwrap();
    assert_eq!(out.text, "{{fn:join a}}");
}

#[test]
fn functions_survive_a_change_of_scopes() {
    let out = resolver()
        .with_scopes(Vec::new())
        .render("{{fn:join a b}}")
        .unwrap();
    assert_eq!(out.text, "a+b");
}
