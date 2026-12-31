pub mod es;
pub mod export;
pub mod store;

use es::{ensure_ok, error_message, request, request_ok, request_profile, EsState};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicUsize;
use std::sync::Mutex;
use store::ClusterProfile;

fn enc_seg(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => out.push(b as char),
            _ => out.push_str(&format!("%{:02X}", b)),
        }
    }
    out
}

fn parse_hosts(input: &Value) -> Vec<String> {
    let raw: Vec<String> = match input {
        Value::String(s) => s.split(',').map(|x| x.trim().to_string()).collect(),
        Value::Array(a) => a.iter().filter_map(|x| x.as_str().map(|s| s.trim().to_string())).collect(),
        _ => Vec::new(),
    };
    raw.into_iter()
        .filter(|s| !s.is_empty())
        .map(|h| {
            if h.starts_with("http://") || h.starts_with("https://") {
                h
            } else {
                format!("http://{h}")
            }
        })
        .collect()
}

fn profile_from_input(state: &EsState, input: &Value) -> Result<ClusterProfile, String> {
    let id = input.get("id").and_then(|x| x.as_str()).unwrap_or("").to_string();
    let existing = {
        let profiles = state.profiles.lock().map_err(|_| "state poisoned")?;
        profiles.iter().find(|p| p.id == id).cloned()
    };
    let gs = |k: &str| input.get(k).and_then(|x| x.as_str()).unwrap_or("").to_string();
    let name = gs("name");
    if name.trim().is_empty() {
        return Err("集群名不能为空".into());
    }
    let hosts = parse_hosts(input.get("hosts").unwrap_or(&Value::Null));
    if hosts.is_empty() {
        return Err("ES 地址不能为空".into());
    }
    let mut password = gs("password");
    let mut api_key = gs("apiKey");
    if let Some(p) = &existing {
        if password.is_empty() {
            password = p.password.clone();
        }
        if api_key.is_empty() {
            api_key = p.api_key.clone();
        }
    }
    Ok(ClusterProfile {
        id,
        name: name.trim().to_string(),
        hosts,
        auth: gs("auth"),
        username: gs("username"),
        password,
        api_key,
        skip_tls_verify: input.get("skipTlsVerify").and_then(|x| x.as_bool()).unwrap_or(false),
        created_at: existing.map(|p| p.created_at).unwrap_or_else(store::now_millis),
    })
}

#[tauri::command]
fn list_clusters(state: tauri::State<'_, EsState>) -> Result<Value, String> {
    let profiles = state.profiles.lock().map_err(|_| "state poisoned")?;
    Ok(Value::Array(profiles.iter().map(store::to_public).collect()))
}

#[tauri::command]
fn save_cluster(state: tauri::State<'_, EsState>, input: Value) -> Result<Value, String> {
    let mut profile = profile_from_input(&state, &input)?;
    let mut profiles = state.profiles.lock().map_err(|_| "state poisoned")?;
    let is_new = profile.id.is_empty()
        || !profiles.iter().any(|p| p.id == profile.id);
    if is_new {
        let t = store::now_millis();
        profile.id = format!("c{t}");
        while profiles.iter().any(|p| p.id == profile.id) {
            profile.id.push('x');
        }
    }
    if let Some(existing) = profiles.iter_mut().find(|p| p.id == profile.id) {
        *existing = profile.clone();
    } else {
        profiles.push(profile.clone());
    }
    store::save_profiles(&profiles);
    drop(profiles);
    store::audit(
        if is_new { "cluster.add" } else { "cluster.update" },
        &profile.name,
        &profile.hosts.join(","),
    );
    Ok(store::to_public(&profile))
}

#[tauri::command]
fn delete_cluster(state: tauri::State<'_, EsState>, id: String) -> Result<(), String> {
    let mut profiles = state.profiles.lock().map_err(|_| "state poisoned")?;
    let name = profiles
        .iter()
        .find(|p| p.id == id)
        .map(|p| p.name.clone())
        .unwrap_or_default();
    profiles.retain(|p| p.id != id);
    store::save_profiles(&profiles);
    drop(profiles);
    if let Ok(mut hosts) = state.hosts.lock() {
        hosts.remove(&id);
    }
    store::audit("cluster.delete", &name, "");
    Ok(())
}

#[tauri::command(async)]
fn test_cluster(state: tauri::State<'_, EsState>, input: Value) -> Result<Value, String> {
    let profile = profile_from_input(&state, &input)?;
    match request_profile(&profile, "GET", "/", None) {
        Ok(resp) if resp.status < 400 => {
            let version = resp
                .body
                .pointer("/version/number")
                .and_then(|x| x.as_str())
                .unwrap_or("?")
                .to_string();
            let cluster_name = resp
                .body
                .get("cluster_name")
                .and_then(|x| x.as_str())
                .unwrap_or("?")
                .to_string();
            Ok(json!({"ok": true, "version": version, "clusterName": cluster_name, "status": resp.status}))
        }
        Ok(resp) => Ok(json!({
            "ok": false,
            "status": resp.status,
            "message": error_message(&resp.body).unwrap_or_else(|| format!("HTTP {}", resp.status))
        })),
        Err(e) => Ok(json!({"ok": false, "message": e})),
    }
}

// ---------- ES data commands ----------

#[tauri::command(async)]
fn get_cluster_health(state: tauri::State<'_, EsState>, id: String) -> Result<Value, String> {
    let resp = request_ok(&state, &id, "GET", "_cluster/health", None)?;
    Ok(resp.body)
}

fn num_from(v: &Value, ptr: &str) -> f64 {
    v.pointer(ptr)
        .and_then(|x| x.as_f64().or_else(|| x.as_str().and_then(|s| s.parse::<f64>().ok())))
        .unwrap_or(0.0)
}

/// Aggregated overview info: cluster identity, status, node/index/doc counts,
/// highest-node CPU/disk/heap, shard totals. Read-only.
pub fn overview_impl(state: &EsState, id: &str) -> Result<Value, String> {
    let root = request_ok(state, id, "GET", "/", None)?;
    let health = request_ok(state, id, "GET", "_cluster/health", None)?;
    let stats = request_ok(
        state,
        id,
        "GET",
        "_cluster/stats?filter_path=indices.count,indices.docs.count,indices.store.size_in_bytes,nodes.count,nodes.jvm.mem.heap_used_in_bytes,nodes.jvm.mem.heap_max_in_bytes",
        None,
    )?;
    let nodes = request_ok(
        state,
        id,
        "GET",
        "_cat/nodes?format=json&h=name,cpu,heap.percent,ram.percent,disk.used_percent,node.role,master",
        None,
    )?;

    let node_rows = nodes.body.as_array().cloned().unwrap_or_default();
    let mut node_total = node_rows.len() as u64;
    if node_total == 0 {
        node_total = num_from(&stats.body, "/nodes/count/total") as u64;
    }
    let mut data_nodes = 0u64;
    let mut master_eligible = 0u64;
    let mut max_cpu = (String::new(), 0f64);
    let mut max_disk = (String::new(), 0f64);
    let mut max_heap = (String::new(), 0f64);
    for r in &node_rows {
        let name = r.get("name").and_then(|x| x.as_str()).unwrap_or("").to_string();
        let role = r.get("node.role").and_then(|x| x.as_str()).unwrap_or("");
        if role.contains('d') {
            data_nodes += 1;
        }
        if role.contains('m') {
            master_eligible += 1;
        }
        let cpu = num_from(r, "/cpu");
        if cpu >= max_cpu.1 {
            max_cpu = (name.clone(), cpu);
        }
        let disk = num_from(r, "/disk.used_percent");
        if disk >= max_disk.1 {
            max_disk = (name.clone(), disk);
        }
        let heap = num_from(r, "/heap.percent");
        if heap >= max_heap.1 {
            max_heap = (name.clone(), heap);
        }
    }
    if data_nodes == 0 {
        data_nodes = num_from(&stats.body, "/nodes/count/data") as u64;
    }
    if master_eligible == 0 {
        master_eligible = num_from(&stats.body, "/nodes/count/master") as u64;
    }
    // heap used/max from cluster stats, node name = highest-heap node
    let heap_used = num_from(&stats.body, "/nodes/jvm/mem/heap_used_in_bytes");
    let heap_max = num_from(&stats.body, "/nodes/jvm/mem/heap_max_in_bytes");
    let heap_pct = if heap_max > 0.0 { heap_used / heap_max * 100.0 } else { max_heap.1 };

    let store_bytes = num_from(&stats.body, "/indices/store/size_in_bytes");
    let active_shards = num_from(&health.body, "/active_shards") as u64;
    let unassigned = num_from(&health.body, "/unassigned_shards") as u64;
    let initializing = num_from(&health.body, "/initializing_shards") as u64;
    let relocating = num_from(&health.body, "/relocating_shards") as u64;

    Ok(json!({
        "rootName": root.body.get("name").and_then(|x| x.as_str()).unwrap_or(""),
        "clusterName": root.body.get("cluster_name").and_then(|x| x.as_str()).unwrap_or(""),
        "version": root.body.pointer("/version/number").and_then(|x| x.as_str()).unwrap_or(""),
        "uuid": root.body.get("cluster_uuid").and_then(|x| x.as_str()).unwrap_or(""),
        "status": health.body.get("status").and_then(|x| x.as_str()).unwrap_or(""),
        "unassignedShards": unassigned,
        "activePrimaryShards": num_from(&health.body, "/active_primary_shards") as u64,
        "activeShards": active_shards,
        "totalShards": active_shards + unassigned + initializing + relocating,
        "nodes": { "total": node_total, "data": data_nodes, "masterEligible": master_eligible },
        "indices": {
            "count": num_from(&stats.body, "/indices/count") as u64,
            "docs": num_from(&stats.body, "/indices/docs/count") as u64,
            "storeBytes": store_bytes as u64
        },
        "cpu": { "node": max_cpu.0, "percent": max_cpu.1 },
        "disk": { "node": max_disk.0, "percent": max_disk.1, "watermarkLow": 85, "watermarkHigh": 90, "watermarkFlood": 95 },
        "heap": { "node": max_heap.0, "usedBytes": heap_used as u64, "maxBytes": heap_max as u64, "percent": heap_pct }
    }))
}

#[tauri::command(async)]
fn get_overview(state: tauri::State<'_, EsState>, id: String) -> Result<Value, String> {
    overview_impl(&state, &id)
}

#[tauri::command(async)]
fn get_nodes(state: tauri::State<'_, EsState>, id: String) -> Result<Value, String> {
    let resp = request_ok(
        &state,
        &id,
        "GET",
        "_cat/nodes?format=json&h=name,ip,heap.percent,ram.percent,cpu,load_1m,role,master,version,uptime",
        None,
    )?;
    Ok(resp.body)
}

#[tauri::command(async)]
fn get_shards(state: tauri::State<'_, EsState>, id: String) -> Result<Value, String> {
    let resp = request_ok(
        &state,
        &id,
        "GET",
        "_cat/shards?format=json&h=index,shard,prirep,state,docs,store,ip,node,unassigned.reason",
        None,
    )?;
    Ok(resp.body)
}

#[tauri::command(async)]
fn get_indices(state: tauri::State<'_, EsState>, id: String) -> Result<Value, String> {
    let resp = request_ok(
        &state,
        &id,
        "GET",
        "_cat/indices?format=json&h=index,health,status,pri,rep,docs.count,docs.deleted,store.size,creation.date",
        None,
    )?;
    let aliases = request(
        &state,
        &id,
        "GET",
        "_cat/aliases?format=json&h=alias,index",
        None,
    );
    let mut alias_map: HashMap<String, Vec<String>> = HashMap::new();
    if let Ok(a) = aliases {
        if let Some(arr) = a.body.as_array() {
            for item in arr {
                let alias = item.get("alias").and_then(|x| x.as_str()).unwrap_or("");
                let index = item.get("index").and_then(|x| x.as_str()).unwrap_or("");
                if !alias.is_empty() && !index.is_empty() {
                    alias_map.entry(index.to_string()).or_default().push(alias.to_string());
                }
            }
        }
    }
    let mut rows = Vec::new();
    if let Some(arr) = resp.body.as_array() {
        for item in arr {
            let name = item.get("index").and_then(|x| x.as_str()).unwrap_or("").to_string();
            let created_raw = item.get("creation.date").and_then(|x| x.as_str()).unwrap_or("");
            let created = created_raw
                .parse::<i64>()
                .ok()
                .and_then(|ms| chrono::DateTime::from_timestamp_millis(ms))
                .map(|dt| dt.with_timezone(&chrono::Local).format("%Y-%m-%d").to_string())
                .unwrap_or_else(|| "-".to_string());
            let aliases = alias_map.get(&name).cloned().unwrap_or_default();
            rows.push(json!({
                "name": name,
                "health": item.get("health").and_then(|x| x.as_str()).unwrap_or(""),
                "status": item.get("status").and_then(|x| x.as_str()).unwrap_or(""),
                "pri": item.get("pri").and_then(|x| x.as_str()).unwrap_or(""),
                "rep": item.get("rep").and_then(|x| x.as_str()).unwrap_or(""),
                "docs": item.get("docs.count").and_then(|x| x.as_str()).unwrap_or(""),
                "docsDeleted": item.get("docs.deleted").and_then(|x| x.as_str()).unwrap_or(""),
                "size": item.get("store.size").and_then(|x| x.as_str()).unwrap_or(""),
                "created": created,
                "aliases": aliases,
            }));
        }
    }
    rows.sort_by(|a, b| {
        let an = a.get("name").and_then(|x| x.as_str()).unwrap_or("");
        let bn = b.get("name").and_then(|x| x.as_str()).unwrap_or("");
        an.cmp(bn)
    });
    Ok(Value::Array(rows))
}

#[tauri::command(async)]
fn get_index_detail(
    state: tauri::State<'_, EsState>,
    id: String,
    index: String,
) -> Result<Value, String> {
    let resp = request_ok(&state, &id, "GET", &enc_seg(&index), None)?;
    let detail = resp
        .body
        .get(&index)
        .cloned()
        .unwrap_or_else(|| resp.body.clone());
    Ok(detail)
}

#[tauri::command(async)]
fn create_index(
    state: tauri::State<'_, EsState>,
    id: String,
    name: String,
    settings: Option<Value>,
    mappings: Option<Value>,
) -> Result<Value, String> {
    let valid = !name.is_empty()
        && name
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '.' || c == '_' || c == '-');
    if !valid {
        return Err("索引名仅允许小写字母、数字、点、下划线、短横线".into());
    }
    let mut body = serde_json::Map::new();
    if let Some(s) = settings {
        if !s.is_null() {
            body.insert("settings".into(), s);
        }
    }
    if let Some(m) = mappings {
        if !m.is_null() {
            body.insert("mappings".into(), m);
        }
    }
    let resp = request_ok(
        &state,
        &id,
        "PUT",
        &enc_seg(&name),
        Some(&Value::Object(body)),
    )?;
    store::audit("index.create", &name, "");
    Ok(resp.body)
}

#[tauri::command(async)]
fn delete_index(state: tauri::State<'_, EsState>, id: String, index: String) -> Result<Value, String> {
    let resp = request_ok(&state, &id, "DELETE", &enc_seg(&index), None)?;
    store::audit("index.delete", &index, "");
    Ok(resp.body)
}

#[tauri::command(async)]
fn flush_index(state: tauri::State<'_, EsState>, id: String, index: String) -> Result<Value, String> {
    let resp = request_ok(&state, &id, "POST", &format!("{}/_flush", enc_seg(&index)), None)?;
    store::audit("index.flush", &index, "");
    Ok(resp.body)
}

#[tauri::command(async)]
fn forcemerge_index(state: tauri::State<'_, EsState>, id: String, index: String) -> Result<Value, String> {
    let body = json!({"max_num_segments": 1});
    let resp = request_ok(&state, &id, "POST", &format!("{}/_forcemerge", enc_seg(&index)), Some(&body))?;
    store::audit("index.forcemerge", &index, "");
    Ok(resp.body)
}

#[tauri::command(async)]
fn clear_index(state: tauri::State<'_, EsState>, id: String, index: String) -> Result<Value, String> {
    let body = json!({"query": {"match_all": {}}});
    let resp = request_ok(
        &state,
        &id,
        "POST",
        &format!("{}/_delete_by_query?refresh=true&conflicts=proceed", enc_seg(&index)),
        Some(&body),
    )?;
    store::audit("index.clear", &index, "delete_by_query match_all");
    Ok(resp.body)
}

#[tauri::command(async)]
fn close_index(state: tauri::State<'_, EsState>, id: String, index: String) -> Result<Value, String> {
    let resp = request_ok(&state, &id, "POST", &format!("{}/_close", enc_seg(&index)), None)?;
    store::audit("index.close", &index, "");
    Ok(resp.body)
}

#[tauri::command(async)]
fn open_index(state: tauri::State<'_, EsState>, id: String, index: String) -> Result<Value, String> {
    let resp = request_ok(&state, &id, "POST", &format!("{}/_open", enc_seg(&index)), None)?;
    store::audit("index.open", &index, "");
    Ok(resp.body)
}

#[tauri::command(async)]
fn search_index(
    state: tauri::State<'_, EsState>,
    id: String,
    index: String,
    body: Value,
) -> Result<Value, String> {
    let resp = request_ok(
        &state,
        &id,
        "POST",
        &format!("{}/_search", enc_seg(&index)),
        Some(&body),
    )?;
    Ok(json!({"status": resp.status, "tookMs": resp.took_ms, "body": resp.body}))
}

#[tauri::command(async)]
fn get_document(
    state: tauri::State<'_, EsState>,
    id: String,
    index: String,
    doc_id: String,
) -> Result<Value, String> {
    let resp = request(
        &state,
        &id,
        "GET",
        &format!("{}/_doc/{}", enc_seg(&index), enc_seg(&doc_id)),
        None,
    )?;
    if resp.status == 404 {
        return Err(format!("文档不存在: {doc_id}"));
    }
    ensure_ok(&resp)?;
    Ok(json!({"status": resp.status, "body": resp.body}))
}

#[tauri::command(async)]
fn save_document(
    state: tauri::State<'_, EsState>,
    id: String,
    index: String,
    doc_id: String,
    source: Value,
) -> Result<Value, String> {
    let resp = request_ok(
        &state,
        &id,
        "PUT",
        &format!("{}/_doc/{}?refresh=true", enc_seg(&index), enc_seg(&doc_id)),
        Some(&source),
    )?;
    store::audit("doc.save", &format!("{index}/{doc_id}"), "");
    Ok(resp.body)
}

#[tauri::command(async)]
fn delete_document(
    state: tauri::State<'_, EsState>,
    id: String,
    index: String,
    doc_id: String,
) -> Result<Value, String> {
    let resp = request_ok(
        &state,
        &id,
        "DELETE",
        &format!("{}/_doc/{}?refresh=true", enc_seg(&index), enc_seg(&doc_id)),
        None,
    )?;
    store::audit("doc.delete", &format!("{index}/{doc_id}"), "");
    Ok(resp.body)
}

#[tauri::command(async)]
fn raw_request(
    state: tauri::State<'_, EsState>,
    id: String,
    method: String,
    path: String,
    body: Option<String>,
) -> Result<Value, String> {
    let trimmed = path.trim().trim_start_matches('/');
    if trimmed.is_empty() {
        return Err("路径不能为空".into());
    }
    let parsed: Option<Value> = match body {
        Some(s) if !s.trim().is_empty() => Some(
            serde_json::from_str(&s).map_err(|e| format!("请求体不是合法 JSON: {e}"))?,
        ),
        _ => None,
    };
    let resp = request(&state, &id, &method, trimmed, parsed.as_ref())?;
    Ok(json!({
        "status": resp.status,
        "tookMs": resp.took_ms,
        "body": resp.body
    }))
}

#[tauri::command(async)]
fn export_data(
    state: tauri::State<'_, EsState>,
    id: String,
    index: String,
    query_body: Value,
    fields: Vec<String>,
    scope: String,
    from: usize,
    size: usize,
    format: String,
    file_path: String,
) -> Result<Value, String> {
    if fields.is_empty() {
        return Err("至少选择一个导出字段".into());
    }
    let docs = export::fetch_docs(&state, &id, &index, &query_body, &scope, from, size)?;
    let rows = export::extract_rows(&docs, &fields);
    export::write_file(&file_path, &format, &fields, &rows)?;
    store::audit("export", &index, &format!("{} rows -> {}", rows.len(), file_path));
    Ok(json!({"rows": rows.len(), "path": file_path}))
}

fn mime_for(path: &Path) -> &'static str {
    match path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase()
        .as_str()
    {
        "html" => "text/html; charset=utf-8",
        "js" | "mjs" => "text/javascript; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "json" => "application/json; charset=utf-8",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "svg" => "image/svg+xml",
        "ico" => "image/x-icon",
        "woff2" => "font/woff2",
        "woff" => "font/woff",
        "ttf" => "font/ttf",
        "wasm" => "application/wasm",
        "txt" => "text/plain; charset=utf-8",
        _ => "application/octet-stream",
    }
}

fn web_root() -> Option<PathBuf> {
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            let web = dir.join("web");
            if web.join("index.html").is_file() {
                return Some(web);
            }
        }
    }
    let dist = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../dist");
    dist.join("index.html").is_file().then_some(dist)
}

fn percent_decode(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let Ok(v) = u8::from_str_radix(&input[i + 1..i + 3], 16) {
                out.push(v);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn serve_web(request: &tauri::http::Request<Vec<u8>>) -> tauri::http::Response<Vec<u8>> {
    let fail = |status: u16, ctype: &str, msg: &str| {
        tauri::http::Response::builder()
            .status(status)
            .header("Content-Type", ctype)
            .body(msg.as_bytes().to_vec())
            .unwrap()
    };
    let Some(root) = web_root() else {
        return fail(
            500,
            "text/html; charset=utf-8",
            "<h3>未找到前端资源目录 web/（需与 esh.exe 同目录）</h3>",
        );
    };
    let raw_path = percent_decode(request.uri().path());
    let rel = raw_path.trim_start_matches('/');
    let rel = if rel.is_empty() { "index.html" } else { rel };
    let candidate = root.join(rel);
    let inside_root = candidate
        .canonicalize()
        .ok()
        .zip(root.canonicalize().ok())
        .map(|(p, r)| p.starts_with(r))
        .unwrap_or(false);
    let target = if inside_root && candidate.is_file() {
        candidate
    } else if !rel.contains('.') {
        root.join("index.html")
    } else {
        return fail(404, "text/plain; charset=utf-8", "404 Not Found");
    };
    match std::fs::read(&target) {
        Ok(data) => tauri::http::Response::builder()
            .status(200)
            .header("Content-Type", mime_for(&target))
            .header("Cache-Control", "no-cache")
            .body(data)
            .unwrap(),
        Err(_) => fail(404, "text/plain; charset=utf-8", "404 Not Found"),
    }
}

fn ai_endpoint(base_url: &str) -> String {
    let b = base_url.trim().trim_end_matches('/');
    if b.ends_with("/chat/completions") {
        b.to_string()
    } else {
        format!("{b}/chat/completions")
    }
}

fn ai_chat_completion(
    entry: &store::AiModel,
    messages: &Value,
    reasoning_effort: Option<&str>,
) -> Result<(String, String), String> {
    if entry.base_url.trim().is_empty() {
        return Err("请先在 设置 → AI 中配置 Base URL".into());
    }
    if entry.model.trim().is_empty() {
        return Err("请先在 设置 → AI 中配置模型".into());
    }
    let url = ai_endpoint(&entry.base_url);
    let tls = ureq::tls::TlsConfig::builder()
        .provider(ureq::tls::TlsProvider::NativeTls)
        .root_certs(ureq::tls::RootCerts::PlatformVerifier)
        .build();
    let config = ureq::Agent::config_builder()
        .timeout_connect(Some(std::time::Duration::from_secs(10)))
        .timeout_global(Some(std::time::Duration::from_secs(120)))
        .http_status_as_error(false)
        .tls_config(tls)
        .build();
    let agent = ureq::Agent::new_with_config(config);
    let mut rb = ureq::http::Request::builder()
        .method("POST")
        .uri(&url)
        .header("Content-Type", "application/json");
    if !entry.api_key.trim().is_empty() {
        rb = rb.header("Authorization", format!("Bearer {}", entry.api_key.trim()));
    }
    let mut body = json!({
        "model": entry.model.trim(),
        "messages": messages,
        "temperature": 0.1,
        "stream": false
    });
    if let Some(effort) = reasoning_effort {
        if matches!(effort, "low" | "medium" | "high") {
            body["reasoning_effort"] = json!(effort);
        }
    }
    let send_body = ureq::SendBody::from_json(&body)
        .map_err(|e| format!("构造 AI 请求失败: {e}"))?;
    let req = rb
        .body(send_body)
        .map_err(|e| format!("AI 请求地址无效: {e}"))?;
    let mut resp = agent
        .run(req)
        .map_err(|e| format!("AI 请求失败: {e}"))?;
    let status = resp.status().as_u16();
    let text = resp
        .body_mut()
        .with_config()
        .limit(8 * 1024 * 1024)
        .lossy_utf8(true)
        .read_to_string()
        .unwrap_or_default();
    let parsed: Value = serde_json::from_str(&text).unwrap_or(Value::Null);
    if !(200..300).contains(&status) {
        let msg = parsed
            .pointer("/error/message")
            .and_then(|x| x.as_str())
            .or_else(|| parsed.get("message").and_then(|x| x.as_str()))
            .map(|s| s.to_string())
            .unwrap_or_else(|| text.chars().take(300).collect());
        return Err(format!("AI 接口错误 HTTP {status}: {msg}"));
    }
    let content = parsed
        .pointer("/choices/0/message/content")
        .and_then(|x| x.as_str())
        .unwrap_or("")
        .to_string();
    if content.is_empty() {
        return Err(format!(
            "AI 返回为空: {}",
            text.chars().take(200).collect::<String>()
        ));
    }
    let model = parsed
        .get("model")
        .and_then(|x| x.as_str())
        .unwrap_or(entry.model.trim())
        .to_string();
    Ok((content, model))
}

fn public_ai_models(st: &store::AiStore) -> Value {
    let models: Vec<Value> = st
        .models
        .iter()
        .map(|m| {
            json!({
                "id": m.id,
                "name": m.name,
                "provider": m.provider,
                "baseUrl": m.base_url,
                "model": m.model,
                "hasApiKey": !m.api_key.is_empty()
            })
        })
        .collect();
    json!({ "models": models, "activeId": st.active_id })
}

#[tauri::command(async)]
fn list_ai_models() -> Result<Value, String> {
    Ok(public_ai_models(&store::load_ai_store()))
}

#[tauri::command(async)]
fn save_ai_model(input: Value) -> Result<Value, String> {
    let mut st = store::load_ai_store();
    let gs = |k: &str| {
        input
            .get(k)
            .and_then(|x| x.as_str())
            .unwrap_or("")
            .trim()
            .to_string()
    };
    let name = gs("name");
    let provider = gs("provider");
    let base_url = gs("baseUrl").trim_end_matches('/').to_string();
    let model = gs("model");
    let api_key = gs("apiKey");
    if name.is_empty() {
        return Err("名称不能为空".into());
    }
    if base_url.is_empty() {
        return Err("Base URL 不能为空".into());
    }
    if model.is_empty() {
        return Err("模型不能为空".into());
    }
    let mut id = gs("id");
    if id.is_empty() {
        let t = store::now_millis();
        id = format!("m{t}");
        while st.models.iter().any(|m| m.id == id) {
            id.push('x');
        }
        st.models.push(store::AiModel {
            id: id.clone(),
            name,
            provider,
            base_url,
            model,
            api_key,
        });
        if st.active_id.is_empty() {
            st.active_id = id;
        }
    } else if let Some(m) = st.models.iter_mut().find(|m| m.id == id) {
        m.name = name;
        m.provider = provider;
        m.base_url = base_url;
        m.model = model;
        if !api_key.is_empty() {
            m.api_key = api_key;
        }
        if input
            .get("clearApiKey")
            .and_then(|x| x.as_bool())
            .unwrap_or(false)
        {
            m.api_key.clear();
        }
    } else {
        return Err("模型不存在".into());
    }
    store::save_ai_store(&st);
    Ok(public_ai_models(&st))
}

#[tauri::command(async)]
fn delete_ai_model(id: String) -> Result<Value, String> {
    let mut st = store::load_ai_store();
    st.models.retain(|m| m.id != id);
    if st.active_id == id {
        st.active_id = st.models.first().map(|m| m.id.clone()).unwrap_or_default();
    }
    store::save_ai_store(&st);
    Ok(public_ai_models(&st))
}

#[tauri::command(async)]
fn set_active_ai_model(id: String) -> Result<Value, String> {
    let mut st = store::load_ai_store();
    if !st.models.iter().any(|m| m.id == id) {
        return Err("模型不存在".into());
    }
    st.active_id = id;
    store::save_ai_store(&st);
    Ok(public_ai_models(&st))
}

#[tauri::command(async)]
fn test_ai_model(input: Value) -> Result<Value, String> {
    let st = store::load_ai_store();
    let id = input.get("id").and_then(|x| x.as_str()).unwrap_or("");
    let mut entry = st
        .models
        .iter()
        .find(|m| m.id == id)
        .cloned()
        .unwrap_or_default();
    let gs = |k: &str| {
        input
            .get(k)
            .and_then(|x| x.as_str())
            .unwrap_or("")
            .trim()
            .to_string()
    };
    let name = gs("name");
    let provider = gs("provider");
    let base_url = gs("baseUrl");
    let model = gs("model");
    let api_key = gs("apiKey");
    if !name.is_empty() {
        entry.name = name;
    }
    if !provider.is_empty() {
        entry.provider = provider;
    }
    if !base_url.is_empty() {
        entry.base_url = base_url.trim_end_matches('/').to_string();
    }
    if !model.is_empty() {
        entry.model = model;
    }
    if !api_key.is_empty() {
        entry.api_key = api_key;
    }
    let messages = json!([{"role": "user", "content": "ping，只回复 OK"}]);
    let (content, _) = ai_chat_completion(&entry, &messages, None)?;
    Ok(json!({"ok": true, "reply": content.chars().take(80).collect::<String>()}))
}

#[tauri::command(async)]
fn ai_chat(
    messages: Value,
    context: Option<Value>,
    model_id: Option<String>,
    reasoning_effort: Option<String>,
) -> Result<Value, String> {
    let st = store::load_ai_store();
    let chosen = model_id
        .as_deref()
        .filter(|s| !s.is_empty())
        .and_then(|id| st.models.iter().find(|m| m.id == id))
        .or_else(|| st.models.iter().find(|m| m.id == st.active_id))
        .or_else(|| st.models.first());
    let Some(entry) = chosen else {
        return Err("请先在 设置 → AI 中添加模型".into());
    };
    let mut system = String::from(
        "你是 Elasticsearch 7.x 的查询助手。根据用户描述和上下文，生成可直接执行的 Query JSON。\
规则：\n\
1. 只输出一个 ```json 代码块，内容是完整的搜索请求体（包含 query，可选 sort/from/size/_source），不要输出多余解释。\n\
2. 使用 Elasticsearch 7.x 语法，不使用 ES 8 新特性。\n\
3. 优先使用上下文列出的索引字段及类型；字段不存在时按常见命名合理推断。\n\
4. 默认 size 20；除非用户指定，不要使用过大的 from/size。\n\
5. 模糊匹配用 wildcard（必要时 text 字段用 match），精确等值用 term，范围用 range。",
    );
    if let Some(ctx) = &context {
        if !ctx.is_null() {
            system.push_str("\n\n上下文（JSON）：\n");
            system.push_str(
                &serde_json::to_string(ctx).unwrap_or_else(|_| "{}".to_string()),
            );
        }
    }
    let mut arr = vec![json!({"role": "system", "content": system})];
    if let Some(ms) = messages.as_array() {
        for m in ms {
            let role = m.get("role").and_then(|x| x.as_str()).unwrap_or("");
            let content = m.get("content").and_then(|x| x.as_str()).unwrap_or("");
            if (role == "user" || role == "assistant") && !content.is_empty() {
                arr.push(json!({"role": role, "content": content}));
            }
        }
    }
    if arr.len() <= 1 {
        return Err("消息不能为空".into());
    }
    let effort = reasoning_effort
        .as_deref()
        .map(|s| s.trim().to_lowercase())
        .filter(|s| matches!(s.as_str(), "low" | "medium" | "high"));
    let (content, model) = ai_chat_completion(entry, &Value::Array(arr), effort.as_deref())?;
    store::audit("ai.chat", &entry.name, &model);
    Ok(json!({
        "content": content,
        "model": model,
        "modelName": entry.name,
        "modelId": entry.id
    }))
}

#[tauri::command(async)]
fn list_ai_sessions() -> Result<Value, String> {
    Ok(store::load_ai_sessions())
}

#[tauri::command(async)]
fn save_ai_sessions(data: Value) -> Result<(), String> {
    store::save_ai_sessions(&data);
    Ok(())
}

#[tauri::command(async)]
fn save_dialog(file_name: String, extension: String) -> Result<Option<String>, String> {
    let ext = extension.trim().trim_start_matches('.').to_lowercase();
    let dialog = rfd::FileDialog::new()
        .set_file_name(&file_name)
        .add_filter(ext.to_uppercase(), &[ext.as_str()]);
    Ok(dialog.save_file().map(|p| p.to_string_lossy().to_string()))
}

#[tauri::command]
fn copy_text(text: String) -> Result<(), String> {
    let mut cb = arboard::Clipboard::new().map_err(|e| e.to_string())?;
    cb.set_text(text).map_err(|e| e.to_string())
}

pub fn run() {
    let profiles = store::load_profiles();
    let state = EsState {
        profiles: Mutex::new(profiles),
        hosts: Mutex::new(HashMap::new()),
        cursor: AtomicUsize::new(0),
    };
    tauri::Builder::default()
        .register_uri_scheme_protocol("esh", |_ctx, request| serve_web(&request))
        .manage(state)
        .invoke_handler(tauri::generate_handler![
            list_clusters,
            save_cluster,
            delete_cluster,
            test_cluster,
            get_cluster_health,
            get_overview,
            get_nodes,
            get_shards,
            get_indices,
            get_index_detail,
            create_index,
            delete_index,
            flush_index,
            forcemerge_index,
            clear_index,
            close_index,
            open_index,
            search_index,
            get_document,
            save_document,
            delete_document,
            raw_request,
            export_data,
            save_dialog,
            list_ai_models,
            save_ai_model,
            delete_ai_model,
            set_active_ai_model,
            test_ai_model,
            ai_chat,
            list_ai_sessions,
            save_ai_sessions,
            copy_text,
        ])
        .run(tauri::generate_context!())
        .expect("error while running esh");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_hosts_adds_scheme_and_splits() {
        let h = parse_hosts(&json!("es1:9200, http://es2:9200 ,"));
        assert_eq!(h, vec!["http://es1:9200", "http://es2:9200"]);
        let h2 = parse_hosts(&json!(["https://a:9200"]));
        assert_eq!(h2, vec!["https://a:9200"]);
    }

    #[test]
    fn enc_seg_escapes_special_chars() {
        assert_eq!(enc_seg("orders-2026.12"), "orders-2026.12");
        assert_eq!(enc_seg("a/b+c"), "a%2Fb%2Bc");
    }
}
