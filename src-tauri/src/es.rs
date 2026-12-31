use crate::store::ClusterProfile;
use base64::{engine::general_purpose::STANDARD, Engine};
use serde_json::Value;
use std::collections::HashMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};

pub const MAX_FAILS: u32 = 3;
pub const BLOCK_SECS: u64 = 30;

#[derive(Default, Clone)]
pub struct HostState {
    pub fails: u32,
    pub blocked_until: Option<Instant>,
}

pub struct EsState {
    pub profiles: Mutex<Vec<ClusterProfile>>,
    pub hosts: Mutex<HashMap<String, Vec<HostState>>>,
    pub cursor: AtomicUsize,
}

pub struct EsResponse {
    pub status: u16,
    pub took_ms: u64,
    pub body: Value,
}

pub fn is_healthy(s: &HostState, now: Instant) -> bool {
    s.blocked_until.map_or(true, |t| t <= now)
}

/// Pick the order of hosts to try: round-robin from `cursor`, healthy hosts first.
pub fn pick_order(states: &mut Vec<HostState>, len: usize, cursor: usize) -> Vec<usize> {
    if states.len() != len {
        states.resize_with(len, HostState::default);
    }
    if len == 0 {
        return Vec::new();
    }
    let now = Instant::now();
    let mut order = Vec::with_capacity(len);
    for i in 0..len {
        let idx = (cursor + i) % len;
        if is_healthy(&states[idx], now) {
            order.push(idx);
        }
    }
    if order.is_empty() {
        for i in 0..len {
            order.push((cursor + i) % len);
        }
    }
    order
}

pub fn mark_result(states: &mut Vec<HostState>, idx: usize, ok: bool) {
    if idx >= states.len() {
        return;
    }
    if ok {
        states[idx].fails = 0;
        states[idx].blocked_until = None;
    } else {
        states[idx].fails += 1;
        if states[idx].fails >= MAX_FAILS {
            states[idx].blocked_until = Some(Instant::now() + Duration::from_secs(BLOCK_SECS));
        }
    }
}

fn build_agent(profile: &ClusterProfile) -> Result<ureq::Agent, String> {
    let tls = ureq::tls::TlsConfig::builder()
        .provider(ureq::tls::TlsProvider::NativeTls)
        .root_certs(ureq::tls::RootCerts::PlatformVerifier)
        .disable_verification(profile.skip_tls_verify)
        .build();
    let config = ureq::Agent::config_builder()
        .timeout_connect(Some(Duration::from_secs(5)))
        .timeout_global(Some(Duration::from_secs(30)))
        .http_status_as_error(false)
        .tls_config(tls)
        .build();
    Ok(ureq::Agent::new_with_config(config))
}

fn send_request(
    agent: &ureq::Agent,
    profile: &ClusterProfile,
    method: &str,
    url: &str,
    body: Option<&Value>,
) -> Result<(u16, String), String> {
    let method = method.trim().to_uppercase();
    let mut rb = ureq::http::Request::builder()
        .method(method.as_str())
        .uri(url);
    if body.is_some() {
        rb = rb.header("Content-Type", "application/json");
    }
    match profile.auth.as_str() {
        "BASIC" => {
            let cred = STANDARD.encode(format!("{}:{}", profile.username, profile.password));
            rb = rb.header("Authorization", format!("Basic {cred}"));
        }
        "API_KEY" => {
            rb = rb.header("Authorization", format!("ApiKey {}", profile.api_key));
        }
        _ => {}
    }
    let send_body = match body {
        Some(b) => ureq::SendBody::from_json(b).map_err(|e| format!("bad request body: {e}"))?,
        None => ureq::SendBody::none(),
    };
    let req = rb
        .body(send_body)
        .map_err(|e| format!("bad request: {e}"))?;
    let mut resp = agent.run(req).map_err(|e| e.to_string())?;
    let status = resp.status().as_u16();
    let text = resp
        .body_mut()
        .with_config()
        .limit(256 * 1024 * 1024)
        .lossy_utf8(true)
        .read_to_string()
        .unwrap_or_default();
    Ok((status, text))
}

pub fn error_message(v: &Value) -> Option<String> {
    let e = v.get("error")?;
    if let Some(s) = e.as_str() {
        return Some(s.to_string());
    }
    if let Some(rc) = e.get("root_cause").and_then(|x| x.as_array()).and_then(|a| a.first()) {
        let t = rc.get("type").and_then(|x| x.as_str()).unwrap_or("");
        let r = rc.get("reason").and_then(|x| x.as_str()).unwrap_or("");
        if !r.is_empty() {
            return Some(if t.is_empty() { r.to_string() } else { format!("{t}: {r}") });
        }
    }
    if let Some(r) = e.get("reason").and_then(|x| x.as_str()) {
        let t = e.get("type").and_then(|x| x.as_str()).unwrap_or("");
        return Some(if t.is_empty() { r.to_string() } else { format!("{t}: {r}") });
    }
    Some(e.to_string())
}

pub fn ensure_ok(resp: &EsResponse) -> Result<(), String> {
    if resp.status >= 400 {
        return Err(error_message(&resp.body).unwrap_or_else(|| format!("HTTP {}", resp.status)));
    }
    Ok(())
}

pub fn request(
    state: &EsState,
    cluster_id: &str,
    method: &str,
    path: &str,
    body: Option<&Value>,
) -> Result<EsResponse, String> {
    let profile = {
        let profiles = state.profiles.lock().map_err(|_| "state poisoned")?;
        profiles
            .iter()
            .find(|p| p.id == cluster_id)
            .cloned()
            .ok_or_else(|| "cluster not found".to_string())?
    };
    if profile.hosts.is_empty() {
        return Err("cluster has no hosts".to_string());
    }
    let cursor = state.cursor.fetch_add(1, Ordering::SeqCst);
    let order = {
        let mut hosts = state.hosts.lock().map_err(|_| "state poisoned")?;
        let entry = hosts.entry(cluster_id.to_string()).or_default();
        pick_order(entry, profile.hosts.len(), cursor)
    };
    let agent = build_agent(&profile)?;
    let mut last_err = String::new();
    for idx in order {
        let host = profile.hosts[idx].trim().trim_end_matches('/');
        let url = format!("{}/{}", host, path.trim_start_matches('/'));
        let started = Instant::now();
        match send_request(&agent, &profile, method, &url, body) {
            Ok((status, text)) => {
                if let Ok(mut hosts) = state.hosts.lock() {
                    let entry = hosts.entry(cluster_id.to_string()).or_default();
                    if entry.len() != profile.hosts.len() {
                        entry.resize_with(profile.hosts.len(), HostState::default);
                    }
                    mark_result(entry, idx, true);
                }
                let parsed = serde_json::from_str(&text).unwrap_or(Value::String(text));
                return Ok(EsResponse {
                    status,
                    took_ms: started.elapsed().as_millis() as u64,
                    body: parsed,
                });
            }
            Err(e) => {
                last_err = format!("{host}: {e}");
                if let Ok(mut hosts) = state.hosts.lock() {
                    let entry = hosts.entry(cluster_id.to_string()).or_default();
                    if entry.len() != profile.hosts.len() {
                        entry.resize_with(profile.hosts.len(), HostState::default);
                    }
                    mark_result(entry, idx, false);
                }
            }
        }
    }
    Err(last_err)
}

/// One-off request with an explicit profile (used for connection tests, no circuit breaker).
pub fn request_profile(
    profile: &ClusterProfile,
    method: &str,
    path: &str,
    body: Option<&Value>,
) -> Result<EsResponse, String> {
    let host = profile
        .hosts
        .first()
        .map(|s| s.trim().trim_end_matches('/'))
        .ok_or_else(|| "cluster has no hosts".to_string())?;
    let url = format!("{}/{}", host, path.trim_start_matches('/'));
    let agent = build_agent(profile)?;
    let started = Instant::now();
    let (status, text) = send_request(&agent, profile, method, &url, body)?;
    let parsed = serde_json::from_str(&text).unwrap_or(Value::String(text));
    Ok(EsResponse {
        status,
        took_ms: started.elapsed().as_millis() as u64,
        body: parsed,
    })
}

/// Perform a request and fail on HTTP error status.
pub fn request_ok(
    state: &EsState,
    cluster_id: &str,
    method: &str,
    path: &str,
    body: Option<&Value>,
) -> Result<EsResponse, String> {
    let resp = request(state, cluster_id, method, path, body)?;
    ensure_ok(&resp)?;
    Ok(resp)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_robin_rotates_starting_host() {
        let mut st = Vec::new();
        assert_eq!(pick_order(&mut st, 3, 0), vec![0, 1, 2]);
        assert_eq!(pick_order(&mut st, 3, 1), vec![1, 2, 0]);
        assert_eq!(pick_order(&mut st, 3, 2), vec![2, 0, 1]);
    }

    #[test]
    fn circuit_breaker_blocks_after_three_failures() {
        let mut st = vec![HostState::default(), HostState::default()];
        mark_result(&mut st, 0, false);
        mark_result(&mut st, 0, false);
        assert!(is_healthy(&st[0], Instant::now()));
        mark_result(&mut st, 0, false);
        assert!(!is_healthy(&st[0], Instant::now()));
        // healthy host still tried first, blocked one skipped
        assert_eq!(pick_order(&mut st, 2, 0), vec![1]);
        // success resets
        mark_result(&mut st, 0, true);
        assert!(is_healthy(&st[0], Instant::now()));
        assert_eq!(pick_order(&mut st, 2, 0).len(), 2);
    }

    #[test]
    fn all_blocked_falls_back_to_all_hosts() {
        let mut st = vec![HostState::default()];
        for _ in 0..MAX_FAILS {
            mark_result(&mut st, 0, false);
        }
        assert_eq!(pick_order(&mut st, 1, 0), vec![0]);
    }

    #[test]
    fn error_message_extracts_reason() {
        let v = serde_json::json!({"error":{"type":"index_not_found_exception","reason":"no such index [x]"},"status":404});
        assert_eq!(error_message(&v).as_deref(), Some("index_not_found_exception: no such index [x]"));
    }
}
