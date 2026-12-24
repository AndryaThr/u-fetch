use super::*;
use serde_json::json;
use uf_model::node::{Map, Node};
use uf_model::record::FromNode;

struct Memory(std::sync::Arc<std::sync::Mutex<Vec<u8>>>);

impl OutputFile for Memory {
    fn write(&mut self, bytes: &[u8]) -> Result<(), CoreError> {
        self.0.lock().unwrap().extend_from_slice(bytes);
        Ok(())
    }

    fn sync(&mut self) -> Result<u64, CoreError> {
        Ok(self.0.lock().unwrap().len() as u64)
    }

    fn truncate(&mut self, length: u64) -> Result<(), CoreError> {
        self.0.lock().unwrap().truncate(length as usize);
        Ok(())
    }

    fn commit(self: Box<Self>) -> Result<(), CoreError> {
        Ok(())
    }

    fn abandon(self: Box<Self>, _keep: bool) {}
}

fn output(file: &str) -> Output {
    let mut map = Map::new();
    map.push("from", Node::string("all"));
    map.push("file", Node::string(file));
    Output::from_node(Node::Map(map), "").unwrap()
}

/// Texte écrit en plusieurs pages, à la suite de `before`.
fn written(output: &Output, before: &str, pages: &[Value]) -> String {
    let text = std::sync::Arc::new(std::sync::Mutex::new(before.as_bytes().to_vec()));
    let target = Box::new(Memory(text.clone()));
    let format = format_of(output).unwrap();
    let mut sink = Sink::new(output, format, "f".into(), target, None).unwrap();
    for page in pages {
        sink.write(
            page.as_array().unwrap(),
            &["s3cret".to_owned(), "42".to_owned()],
        )
        .unwrap();
    }
    sink.commit().unwrap();
    let bytes = text.lock().unwrap().clone();
    String::from_utf8(bytes).unwrap()
}

#[test]
fn csv_columns_come_from_the_first_page() {
    let first = json!([
        {"id": 1, "n": {"a": "x,y", "b": null}},
        {"id": 2, "tags": ["t"], "n.a": "point", "vide": {}}
    ]);
    let second = json!([{"n": {"a": "l1\nl2"}, "ignoré": 1}, "seul"]);
    assert_eq!(
        written(&output("a.csv"), "", &[json!([]), first, second]),
        "id,n.a,n.b,tags,vide\n1,\"x,y\",,,\n2,point,,\"[\"\"t\"\"]\",{}\n,\"l1\nl2\",,,\n,,,,\n"
    );
}

#[test]
fn csv_options_and_append_are_respected() {
    let mut csv = output("a.csv");
    csv.columns = vec!["b".into(), "a.c".into()];
    csv.separator = Some("\\t".into());
    let page = json!([{"a": {"c": 1}, "b": "x"}]);
    assert_eq!(
        written(&csv, "", std::slice::from_ref(&page)),
        "b\ta.c\nx\t1\n"
    );
    // Un export vide garde ses colonnes, un fichier complété n'en a qu'une fois.
    assert_eq!(written(&csv, "", &[]), "b\ta.c\n");
    assert_eq!(written(&csv, "b\ta.c\n", &[page]), "b\ta.c\nx\t1\n");
}

#[test]
fn json_is_always_a_valid_array_and_secrets_are_masked() {
    let page = json!([{"k": "vu s3cret", "n": 42, "m": 7}]);
    assert_eq!(written(&output("a.json"), "", &[]), "[]\n");
    assert_eq!(
        written(&output("a.json"), "", &[page.clone(), json!([1])]),
        "[\n  {\"k\":\"vu ••••\",\"n\":\"••••\",\"m\":7},\n  1\n]\n"
    );
    let mut open = output("a.jsonl");
    open.include_secrets = true;
    assert_eq!(
        written(&open, "", &[page]),
        "{\"k\":\"vu s3cret\",\"n\":42,\"m\":7}\n"
    );
}

#[test]
fn binary_bodies_are_written_as_received() {
    let bytes = vec![0xFF, 0xD8, 0, 1];
    let text = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
    let target = Box::new(Memory(text.clone()));
    write_all(
        &output("a.jpg"),
        OutputFormat::Raw,
        "f".into(),
        target,
        Content::Bytes(bytes.clone()),
        &["x".into()],
    )
    .unwrap();
    assert_eq!(*text.lock().unwrap(), bytes);
}
