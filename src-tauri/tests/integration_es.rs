//! Read-only integration tests against a live Elasticsearch cluster.
//! Target: ES_URL env or default http://192.168.1.45:9200. Never writes/deletes data.

use esh_lib::es::{error_message, request, request_ok, EsState};
use esh_lib::export::{extract_rows, fetch_docs, write_file};
use esh_lib::store::ClusterProfile;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::sync::atomic::AtomicUsize;
use std::sync::Mutex;

const IDX: &str = "tax_person_special_tenancy";

fn es_url() -> String {
    std::env::var("ES_URL").unwrap_or_else(|_| "http://192.168.1.45:9200".into())
}

fn state() -> EsState {
    let profile = ClusterProfile {
        id: "it".into(),
        name: "it".into(),
        hosts: vec![es_url()],
        auth: "NONE".into(),
        username: String::new(),
        password: String::new(),
        api_key: String::new(),
        skip_tls_verify: false,
        created_at: 0,
    };
    EsState {
        profiles: Mutex::new(vec![profile]),
        hosts: Mutex::new(HashMap::new()),
        cursor: AtomicUsize::new(0),
    }
}

fn first_fields(st: &EsState) -> Vec<String> {
    let resp = request_ok(st, "it", "GET", IDX, None).unwrap();
    let props = resp.body[IDX]["mappings"]["properties"]
        .as_object()
        .expect("mappings.properties");
    props.keys().cloned().collect()
}

#[test]
fn root_health_and_version_readonly() {
    let st = state();
    let root = request_ok(&st, "it", "GET", "/", None).unwrap();
    let ver = root.body["version"]["number"].as_str().unwrap_or("");
    assert!(ver.starts_with("7."), "expected ES 7.x, got {ver}");
    let h = request_ok(&st, "it", "GET", "_cluster/health", None).unwrap();
    let status = h.body["status"].as_str().unwrap_or("");
    assert!(["green", "yellow", "red"].contains(&status), "unexpected status {status}");
    assert!(h.body["number_of_nodes"].as_u64().unwrap_or(0) >= 1);
    println!("cluster: {} ES {} status={}", h.body["cluster_name"], ver, status);
}

#[test]
fn cat_nodes_shards_indices_readonly() {
    let st = state();
    let nodes = request_ok(
        &st,
        "it",
        "GET",
        "_cat/nodes?format=json&h=name,ip,heap.percent,ram.percent,cpu,load_1m,role,master,version,uptime",
        None,
    )
    
    .unwrap();
    let n = nodes.body.as_array().expect("nodes array");
    assert!(!n.is_empty());
    assert!(n[0].get("name").is_some());
    assert!(n[0].get("master").is_some());

    let shards = request_ok(
        &st,
        "it",
        "GET",
        "_cat/shards?format=json&h=index,shard,prirep,state,docs,store,ip,node,unassigned.reason",
        None,
    )
    
    .unwrap();
    assert!(!shards.body.as_array().unwrap().is_empty());

    let idx = request_ok(
        &st,
        "it",
        "GET",
        "_cat/indices?format=json&h=index,health,status,pri,rep,docs.count,docs.deleted,store.size,creation.date",
        None,
    )
    
    .unwrap();
    let rows = idx.body.as_array().unwrap();
    assert!(rows.iter().any(|r| r["index"] == IDX), "test index must exist");
    assert!(rows[0].get("creation.date").is_some());
    // aliases endpoint (cat)
    let al = request_ok(&st, "it", "GET", "_cat/aliases?format=json&h=alias,index", None).unwrap();
    assert!(al.body.is_array());
    println!("nodes={} shards={} indices={}", n.len(), shards.body.as_array().unwrap().len(), rows.len());
}

#[test]
fn index_detail_search_and_doc_readonly() {
    let st = state();
    let fields = first_fields(&st);
    assert!(!fields.is_empty(), "index should have mapped fields");
    let f0 = fields[0].clone();

    // detail returns mappings/settings/aliases
    let detail = request_ok(&st, "it", "GET", IDX, None).unwrap();
    let d = &detail.body[IDX];
    assert!(d.get("mappings").is_some());
    assert!(d.get("settings").is_some());
    assert!(d.get("aliases").is_some());

    // match_all paging
    let body = json!({"query":{"match_all":{}}, "from":0, "size":2, "sort":[{"_doc":{"order":"asc"}}]});
    let r = request_ok(&st, "it", "POST", &format!("{IDX}/_search"), Some(&body)).unwrap();
    let hits = r.body["hits"]["hits"].as_array().unwrap();
    assert_eq!(hits.len(), 2);
    let total = r.body["hits"]["total"]["value"].as_u64().unwrap_or(0);
    assert!(total >= 2);

    // filter shapes: pick fields by mapped type (text-like vs numeric/date)
    let props = d["mappings"]["properties"].as_object().unwrap();
    let text_field = props
        .iter()
        .find(|(_, v)| matches!(v["type"].as_str(), Some("keyword") | Some("text") | Some("string")))
        .map(|(k, _)| k.clone());
    let num_field = props
        .iter()
        .find(|(_, v)| {
            matches!(
                v["type"].as_str(),
                Some("long") | Some("integer") | Some("double") | Some("float") | Some("date") | Some("short")
            )
        })
        .map(|(k, _)| k.clone());

    let q_exists = json!({"query":{"bool":{"must":[{"exists":{"field": f0.clone()}}]}},"size":1});
    let rr = request_ok(&st, "it", "POST", &format!("{IDX}/_search"), Some(&q_exists));
    assert!(rr.is_ok(), "exists query failed: {:?}", rr.err());

    if let Some(tf) = text_field.clone() {
        let mut term_map = serde_json::Map::new();
        term_map.insert(tf.clone(), json!("__no_such_value__"));
        let q_term = json!({"query":{"bool":{"must":[{"exists":{"field": tf.clone()}}],"must_not":[{"term": Value::Object(term_map)}]}},"size":1});
        let mut wild_map = serde_json::Map::new();
        wild_map.insert(tf.clone(), json!({"value":"*a*"}));
        let q_wild = json!({"query":{"bool":{"must":[{"wildcard": Value::Object(wild_map)}]}},"size":1});
        let mut pref_map = serde_json::Map::new();
        pref_map.insert(tf.clone(), json!("a"));
        let q_pref = json!({"query":{"bool":{"must":[{"prefix": Value::Object(pref_map)}]}},"size":1});
        for (name, q) in [("term/must_not", q_term), ("wildcard", q_wild), ("prefix", q_pref)] {
            let rr = request_ok(&st, "it", "POST", &format!("{IDX}/_search"), Some(&q));
            assert!(rr.is_ok(), "{name} query on {tf} failed: {:?}", rr.err());
        }
    } else {
        println!("skip text-field filter checks: no keyword/text field in mapping");
    }

    if let Some(nf) = num_field.clone() {
        let mut range_map = serde_json::Map::new();
        range_map.insert(nf.clone(), json!({"gte": 0}));
        let mut range_clause = serde_json::Map::new();
        range_clause.insert("range".into(), Value::Object(range_map));
        let q_range = json!({"query":{"bool":{"must":[Value::Object(range_clause)]}},"size":1});
        let rr = request_ok(&st, "it", "POST", &format!("{IDX}/_search"), Some(&q_range));
        assert!(rr.is_ok(), "range query on {nf} failed: {:?}", rr.err());
    } else {
        println!("skip range check: no numeric/date field in mapping");
    }

    // get doc by id (read-only)
    let doc_id = hits[0]["_id"].as_str().unwrap();
    let doc = request_ok(&st, "it", "GET", &format!("{IDX}/_doc/{}", doc_id), None).unwrap();
    assert!(doc.body.get("_source").is_some());
    assert_eq!(doc.body["_id"], doc_id);

    // 404 error path
    let miss = request(&st, "it", "POST", "esh_nonexistent_index_zz/_search", Some(&json!({"query":{"match_all":{}}}))).unwrap();
    assert_eq!(miss.status, 404);
    let msg = error_message(&miss.body).unwrap_or_default();
    assert!(msg.contains("index_not_found_exception"), "got: {msg}");

    println!("detail fields={} first_hit_id={} total={}", fields.len(), doc_id, total);
}

#[test]
fn overview_aggregation_readonly() {
    let st = state();
    let ov = esh_lib::overview_impl(&st, "it").unwrap();
    assert_eq!(ov["clusterName"], "docker-cluster");
    assert!(ov["version"].as_str().unwrap().starts_with("7."));
    assert!(!ov["uuid"].as_str().unwrap().is_empty());
    let st_status = ov["status"].as_str().unwrap();
    assert!(["green", "yellow", "red"].contains(&st_status));
    assert!(ov["nodes"]["total"].as_u64().unwrap() >= 1);
    assert!(ov["nodes"]["data"].as_u64().unwrap() >= 1);
    assert!(ov["nodes"]["masterEligible"].as_u64().unwrap() >= 1);
    assert!(ov["indices"]["count"].as_u64().unwrap() >= 1);
    assert!(ov["indices"]["docs"].as_u64().unwrap() > 0);
    assert!(ov["indices"]["storeBytes"].as_u64().unwrap() > 0);
    assert!(ov["activePrimaryShards"].as_u64().unwrap() > 0);
    assert!(ov["totalShards"].as_u64().unwrap() >= ov["activeShards"].as_u64().unwrap());
    assert!(!ov["cpu"]["node"].as_str().unwrap().is_empty());
    assert!(!ov["disk"]["node"].as_str().unwrap().is_empty());
    assert_eq!(ov["disk"]["watermarkLow"], 85);
    assert!(ov["heap"]["maxBytes"].as_u64().unwrap() > 0);
    assert!(ov["heap"]["percent"].as_f64().unwrap() > 0.0);
    println!(
        "overview: cluster={} v{} status={} nodes={} indices={} docs={} store={}GB shards={}+{} cpu={}% disk={}% heap={:.1}%",
        ov["clusterName"], ov["version"], st_status,
        ov["nodes"]["total"], ov["indices"]["count"], ov["indices"]["docs"],
        ov["indices"]["storeBytes"].as_u64().unwrap() / 1024 / 1024 / 1024,
        ov["activePrimaryShards"], ov["totalShards"],
        ov["cpu"]["percent"], ov["disk"]["percent"], ov["heap"]["percent"]
    );
}

#[test]
fn raw_request_count_with_body_readonly() {
    let st = state();
    let r = request_ok(&st, "it", "POST", &format!("{IDX}/_count"), Some(&json!({"query":{"match_all":{}}}))).unwrap();
    assert!(r.body["count"].as_u64().unwrap() >= 6);
    // GET with query params
    let h = request_ok(&st, "it", "GET", "_cluster/health?pretty=false", None).unwrap();
    assert_eq!(h.status, 200);
}

#[test]
fn export_readonly_all_formats() {
    let st = state();
    let fields = first_fields(&st);
    let mut selected: Vec<String> = vec!["_id".into()];
    selected.extend(fields.iter().take(2).cloned());
    let query = json!({"query":{"match_all":{}}});

    let docs = fetch_docs(&st, "it", IDX, &query, "all", 0, 0).unwrap();
    assert!(docs.len() >= 6, "expected >= 6 docs, got {}", docs.len());
    let rows = extract_rows(&docs, &selected);
    assert_eq!(rows.len(), docs.len());

    let dir = std::env::temp_dir().join("esh_it");
    std::fs::create_dir_all(&dir).unwrap();
    for (fmt, name) in [("xlsx", "it.xlsx"), ("csv", "it.csv"), ("jsonl", "it.jsonl")] {
        let p = dir.join(name);
        let ps = p.to_str().unwrap();
        write_file(ps, fmt, &selected, &rows).unwrap();
        let meta = std::fs::metadata(&p).unwrap();
        assert!(meta.len() > 50, "{fmt} file too small");
        if fmt == "xlsx" {
            let bytes = std::fs::read(&p).unwrap();
            assert_eq!(&bytes[..2], b"PK", "xlsx must be a zip");
        }
        if fmt == "csv" {
            let text = std::fs::read_to_string(&p).unwrap();
            let lines = text.lines().count();
            assert_eq!(lines, docs.len() + 1, "csv header + rows");
        }
        if fmt == "jsonl" {
            let text = std::fs::read_to_string(&p).unwrap();
            let l = text.lines().count();
            assert_eq!(l, docs.len());
            let first: Value = serde_json::from_str(text.lines().next().unwrap()).unwrap();
            assert!(first.get("_id").is_some());
        }
        println!("exported {fmt}: {} ({} bytes, {} rows)", ps, meta.len(), rows.len());
    }

    // page scope export
    let page_docs = fetch_docs(&st, "it", IDX, &query, "page", 0, 2).unwrap();
    assert_eq!(page_docs.len(), 2);
}
