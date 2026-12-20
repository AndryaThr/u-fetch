//! Historique : masquage par défaut, FTS, rejeu exact et purge (plan 18).

use uf_core::db::{HistoryFilter, LocalDb, NewHistory};
use uf_core::exec::{Header, RequestBody, ResolvedRequest, ResponseMeta, Timings};
use uf_core::history::{self, HistoryPolicy, HistoryQuery, HistoryRecord};
use uf_model::node::{Map, Node};
use uf_model::record::FromNode;
use uf_model::settings::RequestDefaults;

fn request() -> ResolvedRequest {
    ResolvedRequest {
        method: "GET".into(),
        url: "https://example.test/users?q=super-secret".into(),
        headers: vec![Header::new("Authorization", "Bearer super-secret")],
        body: RequestBody::Bytes(b"body super-secret".to_vec()),
        settings: RequestDefaults::from_node(Node::Map(Map::new()), "").unwrap(),
        ca_file: None,
        digest: None,
    }
}

fn meta(status: u16) -> ResponseMeta {
    ResponseMeta {
        status,
        reason: if status == 200 {
            "OK".into()
        } else {
            "Not Found".into()
        },
        version: "HTTP/1.1".into(),
        headers: vec![Header::new("Content-Type", "application/json")],
        size: 30.0,
        timings: Timings {
            total: 12.5,
            ..Timings::default()
        },
        remote_ip: Some("127.0.0.1".into()),
        url: "https://example.test/users".into(),
        redirects: 0,
        on_disk: false,
        compressed_size: None,
        set_cookies: Vec::new(),
    }
}

fn record(db: &LocalDb, id: u32, status: u16, secret: bool) -> f64 {
    history::record(
        db,
        &HistoryRecord {
            exec_id: id,
            collection_id: "C1",
            item_id: "R1",
            request: &request(),
            meta: &meta(status),
            body: b"response super-secret and example".as_slice(),
            secret_values: &["super-secret".to_owned()],
            policy: HistoryPolicy {
                save_secrets: secret,
                ..HistoryPolicy::default()
            },
        },
    )
    .unwrap()
}

#[test]
fn records_masked_by_default_and_searches_all_fields() {
    let db = LocalDb::open_in_memory().unwrap();
    let id = record(&db, 1, 200, false);
    let detail = history::get(&db, id).unwrap().unwrap();
    let text = serde_json::to_string(&detail.request.0).unwrap();
    assert!(!text.contains("super-secret"), "{text}");
    assert!(text.contains("••••"));
    assert!(!detail.response_body.unwrap().contains("super-secret"));
    assert_eq!(detail.row.status, Some(200.0));
    assert_eq!(detail.row.host, "example.test");
    assert_eq!(detail.row.duration_ms, 12.5);

    let by_text = history::query(
        &db,
        &HistoryQuery {
            text: Some("example".into()),
            limit: 10,
            ..HistoryQuery::default()
        },
    )
    .unwrap();
    assert_eq!(by_text.len(), 1);
    assert_eq!(by_text[0].id, id);

    let by_status = history::query(
        &db,
        &HistoryQuery {
            status: Some(404),
            limit: 10,
            ..HistoryQuery::default()
        },
    )
    .unwrap();
    assert!(by_status.is_empty());
    let by_collection = history::query(
        &db,
        &HistoryQuery {
            collection: Some("C1".into()),
            limit: 10,
            ..HistoryQuery::default()
        },
    )
    .unwrap();
    assert_eq!(by_collection.len(), 1);
}

#[test]
fn exact_replay_keeps_request_and_diff_works() {
    let db = LocalDb::open_in_memory().unwrap();
    let id = record(&db, 1, 200, true);
    let replayed = history::replay_exact(&db, id).unwrap();
    assert_eq!(replayed.method, "GET");
    assert_eq!(replayed.url, "https://example.test/users?q=super-secret");
    assert_eq!(replayed.headers[0].value, "Bearer super-secret");
    assert_eq!(
        replayed.body,
        RequestBody::Bytes(b"body super-secret".to_vec())
    );
    assert!(history::diff("a\nb\n", "a\nc\n").contains("-b"));
    assert!(history::diff("a\nb\n", "a\nc\n").contains("+c"));
    assert_eq!(
        history::replay_exact(&db, 999.0).unwrap_err().code,
        "history-unknown"
    );
}

#[test]
fn no_bodies_and_pruning_by_age_or_count() {
    let db = LocalDb::open_in_memory().unwrap();
    let no_body = history::record(
        &db,
        &HistoryRecord {
            exec_id: 9,
            collection_id: "C1",
            item_id: "",
            request: &request(),
            meta: &meta(204),
            body: b"x",
            secret_values: &[],
            policy: HistoryPolicy {
                save_bodies: false,
                ..HistoryPolicy::default()
            },
        },
    )
    .unwrap();
    assert!(
        history::get(&db, no_body)
            .unwrap()
            .unwrap()
            .response_body
            .is_none()
    );

    for index in 0..5 {
        record(&db, 100 + index, 200, false);
    }
    assert_eq!(history::clear(&db).unwrap(), 6);
    assert!(
        history::query(
            &db,
            &HistoryQuery {
                limit: 10,
                ..HistoryQuery::default()
            }
        )
        .unwrap()
        .is_empty()
    );

    for index in 0..4 {
        record(&db, 200 + index, 200, false);
    }
    let removed = db.history_prune(None, 2).unwrap();
    assert_eq!(removed, 2);
    assert_eq!(
        history::query(
            &db,
            &HistoryQuery {
                limit: 10,
                ..HistoryQuery::default()
            }
        )
        .unwrap()
        .len(),
        2
    );
    let removed = db.history_prune(Some(i64::MAX), 10).unwrap();
    assert_eq!(removed, 2);
}

#[test]
fn history_filter_direct_queries_and_fts_escapes() {
    let db = LocalDb::open_in_memory().unwrap();
    record(&db, 1, 200, false);
    let filter = HistoryFilter {
        text: Some("example \"quoted\"".into()),
        ..HistoryFilter::default()
    };
    // Une requête FTS mal formée côté utilisateur ne doit pas faire échouer la requête.
    let rows = db.history_query(&filter, 0, 10).unwrap();
    assert!(rows.is_empty());
    // La recherche par text reste utilisable avec un terme simple.
    let rows = db
        .history_query(
            &HistoryFilter {
                text: Some("example".into()),
                ..HistoryFilter::default()
            },
            0,
            10,
        )
        .unwrap();
    assert_eq!(rows.len(), 1);
    let inserted = db
        .history_insert(&NewHistory {
            exec_id: 1,
            collection_id: "C1".into(),
            item_id: String::new(),
            sent_at: 1,
            method: "GET".into(),
            url: "https://x.test/".into(),
            host: "x.test".into(),
            status: None,
            duration_ms: 0.0,
            size: 0.0,
            request: vec![],
            response_meta: None,
            response_body: None,
            body_truncated: false,
            request_text: String::new(),
            response_text: String::new(),
        })
        .unwrap();
    assert!(inserted > 0.0);
    assert!(db.history_get(inserted).unwrap().is_some());
    assert!(db.history_delete(inserted).unwrap());
}
#[test]
fn default_masks_leave_no_secret_in_database_files() {
    let dir = std::env::temp_dir().join(format!("uf-history-mask-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("local.db");
    let db = LocalDb::open(&path).unwrap();
    record(&db, 1, 200, false);
    drop(db);
    for suffix in ["", "-wal", "-shm"] {
        let file = dir.join(format!("local.db{suffix}"));
        if let Ok(bytes) = std::fs::read(&file) {
            assert!(
                !bytes
                    .windows(b"super-secret".len())
                    .any(|window| window == b"super-secret"),
                "secret en clair dans {}",
                file.display()
            );
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
}
