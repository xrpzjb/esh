use aes_gcm::aead::rand_core::RngCore;
use aes_gcm::aead::{Aead, KeyInit, OsRng};
use aes_gcm::{Aes256Gcm, Nonce};
use base64::{engine::general_purpose::STANDARD as B64, Engine};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

fn home() -> PathBuf {
    std::env::var_os("USERPROFILE")
        .or_else(|| std::env::var_os("HOME"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."))
}

pub fn esh_dir() -> PathBuf {
    home().join(".esh")
}
fn key_path() -> PathBuf {
    esh_dir().join("key")
}
fn clusters_path() -> PathBuf {
    esh_dir().join("clusters.json")
}
fn logs_dir() -> PathBuf {
    esh_dir().join("logs")
}

pub fn now_millis() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

fn load_key() -> [u8; 32] {
    let dir = esh_dir();
    let _ = fs::create_dir_all(&dir);
    let p = key_path();
    if let Ok(text) = fs::read_to_string(&p) {
        if let Ok(bytes) = B64.decode(text.trim()) {
            if bytes.len() == 32 {
                let mut k = [0u8; 32];
                k.copy_from_slice(&bytes);
                return k;
            }
        }
    }
    let mut k = [0u8; 32];
    OsRng.fill_bytes(&mut k);
    let _ = fs::write(&p, B64.encode(k));
    k
}

pub fn encrypt(plain: &str) -> String {
    if plain.is_empty() {
        return String::new();
    }
    let key = load_key();
    let cipher = Aes256Gcm::new_from_slice(&key).expect("aes key");
    let mut iv = [0u8; 12];
    OsRng.fill_bytes(&mut iv);
    match cipher.encrypt(Nonce::from_slice(&iv), plain.as_bytes()) {
        Ok(ct) => {
            let mut buf = Vec::with_capacity(12 + ct.len());
            buf.extend_from_slice(&iv);
            buf.extend_from_slice(&ct);
            format!("enc:{}", B64.encode(buf))
        }
        Err(_) => String::new(),
    }
}

pub fn decrypt(stored: &str) -> String {
    if stored.is_empty() || !stored.starts_with("enc:") {
        return stored.to_string();
    }
    let key = load_key();
    let cipher = Aes256Gcm::new_from_slice(&key).expect("aes key");
    let Ok(raw) = B64.decode(&stored[4..]) else {
        return String::new();
    };
    if raw.len() < 12 {
        return String::new();
    }
    let (iv, ct) = raw.split_at(12);
    match cipher.decrypt(Nonce::from_slice(iv), ct) {
        Ok(pt) => String::from_utf8_lossy(&pt).to_string(),
        Err(_) => String::new(),
    }
}

#[derive(Clone, Serialize, Deserialize)]
pub struct ClusterProfile {
    pub id: String,
    pub name: String,
    pub hosts: Vec<String>,
    #[serde(default = "default_auth")]
    pub auth: String,
    #[serde(default)]
    pub username: String,
    #[serde(default)]
    pub password: String,
    #[serde(default)]
    pub api_key: String,
    #[serde(default)]
    pub skip_tls_verify: bool,
    #[serde(default)]
    pub created_at: u64,
}

fn default_auth() -> String {
    "NONE".to_string()
}

/// Profile as persisted to disk (secrets encrypted).
#[derive(Clone, Serialize, Deserialize)]
struct StoredProfile {
    id: String,
    name: String,
    hosts: Vec<String>,
    #[serde(default = "default_auth")]
    auth: String,
    #[serde(default)]
    username: String,
    #[serde(default)]
    password: String,
    #[serde(default)]
    api_key: String,
    #[serde(default)]
    skip_tls_verify: bool,
    #[serde(default)]
    created_at: u64,
}

#[derive(Serialize, Deserialize, Default)]
struct StoredFile {
    #[serde(default)]
    profiles: Vec<StoredProfile>,
}

pub fn load_profiles() -> Vec<ClusterProfile> {
    let Ok(text) = fs::read_to_string(clusters_path()) else {
        return Vec::new();
    };
    let text = text.trim_start_matches('\u{feff}');
    let Ok(file) = serde_json::from_str::<StoredFile>(text) else {
        return Vec::new();
    };
    file.profiles
        .into_iter()
        .map(|p| ClusterProfile {
            id: p.id,
            name: p.name,
            hosts: p.hosts,
            auth: p.auth,
            username: p.username,
            password: decrypt(&p.password),
            api_key: decrypt(&p.api_key),
            skip_tls_verify: p.skip_tls_verify,
            created_at: p.created_at,
        })
        .collect()
}

pub fn save_profiles(profiles: &[ClusterProfile]) {
    let _ = fs::create_dir_all(esh_dir());
    let file = StoredFile {
        profiles: profiles
            .iter()
            .map(|p| StoredProfile {
                id: p.id.clone(),
                name: p.name.clone(),
                hosts: p.hosts.clone(),
                auth: p.auth.clone(),
                username: p.username.clone(),
                password: encrypt(&p.password),
                api_key: encrypt(&p.api_key),
                skip_tls_verify: p.skip_tls_verify,
                created_at: p.created_at,
            })
            .collect(),
    };
    if let Ok(text) = serde_json::to_string_pretty(&file) {
        let _ = fs::write(clusters_path(), text);
    }
}

fn ai_path() -> PathBuf {
    esh_dir().join("ai.json")
}

#[derive(Clone, Default)]
pub struct AiModel {
    pub id: String,
    pub name: String,
    pub provider: String,
    pub base_url: String,
    pub model: String,
    pub api_key: String,
}

pub struct AiStore {
    pub models: Vec<AiModel>,
    pub active_id: String,
}

#[derive(Serialize, Deserialize, Default)]
struct StoredAiModel {
    #[serde(default)]
    id: String,
    #[serde(default)]
    name: String,
    #[serde(default)]
    provider: String,
    #[serde(default)]
    base_url: String,
    #[serde(default)]
    model: String,
    #[serde(default)]
    api_key: String,
}

#[derive(Serialize, Deserialize, Default)]
struct StoredAi {
    #[serde(default)]
    active_id: String,
    #[serde(default)]
    models: Vec<StoredAiModel>,
    #[serde(default)]
    base_url: String,
    #[serde(default)]
    model: String,
    #[serde(default)]
    api_key: String,
}

pub fn load_ai_store() -> AiStore {
    let Ok(text) = fs::read_to_string(ai_path()) else {
        return AiStore {
            models: Vec::new(),
            active_id: String::new(),
        };
    };
    let text = text.trim_start_matches('\u{feff}');
    let Ok(s) = serde_json::from_str::<StoredAi>(text) else {
        return AiStore {
            models: Vec::new(),
            active_id: String::new(),
        };
    };
    let mut models: Vec<AiModel> = s
        .models
        .into_iter()
        .map(|m| AiModel {
            id: m.id,
            name: m.name,
            provider: m.provider,
            base_url: m.base_url,
            model: m.model,
            api_key: decrypt(&m.api_key),
        })
        .collect();
    if models.is_empty() && !s.base_url.trim().is_empty() && !s.model.trim().is_empty() {
        models.push(AiModel {
            id: "legacy".to_string(),
            name: "默认模型".to_string(),
            provider: "custom".to_string(),
            base_url: s.base_url,
            model: s.model,
            api_key: decrypt(&s.api_key),
        });
    }
    let mut active_id = s.active_id;
    if models.is_empty() {
        active_id.clear();
    } else if !models.iter().any(|m| m.id == active_id) {
        active_id = models[0].id.clone();
    }
    AiStore { models, active_id }
}

pub fn save_ai_store(store: &AiStore) {
    let _ = fs::create_dir_all(esh_dir());
    let file = StoredAi {
        active_id: store.active_id.clone(),
        models: store
            .models
            .iter()
            .map(|m| StoredAiModel {
                id: m.id.clone(),
                name: m.name.clone(),
                provider: m.provider.clone(),
                base_url: m.base_url.clone(),
                model: m.model.clone(),
                api_key: encrypt(&m.api_key),
            })
            .collect(),
        base_url: String::new(),
        model: String::new(),
        api_key: String::new(),
    };
    if let Ok(text) = serde_json::to_string_pretty(&file) {
        let _ = fs::write(ai_path(), text);
    }
}

fn ai_sessions_path() -> PathBuf {
    esh_dir().join("ai_sessions.json")
}

pub fn load_ai_sessions() -> Value {
    let empty = || json!({"sessions": [], "activeId": ""});
    let Ok(text) = fs::read_to_string(ai_sessions_path()) else {
        return empty();
    };
    let text = text.trim_start_matches('\u{feff}');
    match serde_json::from_str::<Value>(text) {
        Ok(v) if v.is_object() => v,
        _ => empty(),
    }
}

pub fn save_ai_sessions(v: &Value) {
    let _ = fs::create_dir_all(esh_dir());
    if let Ok(text) = serde_json::to_string_pretty(v) {
        let _ = fs::write(ai_sessions_path(), text);
    }
}

pub fn audit(action: &str, target: &str, detail: &str) {
    let dir = logs_dir();
    let _ = fs::create_dir_all(&dir);
    let line = format!(
        "{} [{}] {} | {} | {}\n",
        chrono::Local::now().format("%Y-%m-%d %H:%M:%S"),
        "AUDIT",
        action,
        target,
        detail
    );
    if let Ok(mut f) = OpenOptions::new()
        .create(true)
        .append(true)
        .open(dir.join("audit.log"))
    {
        let _ = f.write_all(line.as_bytes());
    }
}

pub fn log(msg: &str) {
    let dir = logs_dir();
    let _ = fs::create_dir_all(&dir);
    let line = format!(
        "{} [INFO] {}\n",
        chrono::Local::now().format("%Y-%m-%d %H:%M:%S"),
        msg
    );
    if let Ok(mut f) = OpenOptions::new()
        .create(true)
        .append(true)
        .open(dir.join("esh.log"))
    {
        let _ = f.write_all(line.as_bytes());
    }
}

/// Return a copy safe to send to the UI: secrets are omitted, presence flags added.
pub fn to_public(p: &ClusterProfile) -> Value {
    json!({
        "id": p.id,
        "name": p.name,
        "hosts": p.hosts,
        "auth": p.auth,
        "username": p.username,
        "hasPassword": !p.password.is_empty(),
        "hasApiKey": !p.api_key.is_empty(),
        "skipTlsVerify": p.skip_tls_verify,
        "createdAt": p.created_at,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encrypt_decrypt_roundtrip_and_ciphertext_differs() {
        let plain = "s3cr3t-pass-张三";
        let c1 = encrypt(plain);
        let c2 = encrypt(plain);
        assert!(c1.starts_with("enc:"));
        assert_ne!(c1, plain);
        assert!(!c1.contains("s3cr3t"));
        // random IV per encryption -> different ciphertexts
        assert_ne!(c1, c2);
        assert_eq!(decrypt(&c1), plain);
        assert_eq!(decrypt(&c2), plain);
        assert_eq!(decrypt(""), "");
    }

    #[test]
    fn to_public_hides_secrets() {
        let p = ClusterProfile {
            id: "1".into(),
            name: "n".into(),
            hosts: vec!["http://x:9200".into()],
            auth: "BASIC".into(),
            username: "u".into(),
            password: "pw".into(),
            api_key: "k".into(),
            skip_tls_verify: false,
            created_at: 0,
        };
        let v = to_public(&p);
        assert_eq!(v["hasPassword"], true);
        assert_eq!(v["hasApiKey"], true);
        assert!(v.get("password").is_none());
        assert!(v.get("apiKey").is_none());
    }
}
