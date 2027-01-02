use serde::Serialize;
use std::io::Write;
use std::sync::{Arc, RwLock};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tokio::net::TcpStream;

use crate::config::Service;

#[derive(Clone, Default, Serialize)]
pub struct ServiceStatus {
    /// None = serviço local (sem URL absoluta) ou ainda não verificado.
    pub up: Option<bool>,
    pub ms: Option<u32>,
    pub checked: Option<u64>,
    /// Disponibilidade no período (0–100), quando há histórico.
    pub up24: Option<f32>,
    pub up7: Option<f32>,
    /// Estado do contêiner Docker associado, quando houver.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub container_state: Option<String>,
}

#[derive(Clone)]
pub struct StatusStore(Arc<RwLock<Vec<ServiceStatus>>>);

impl StatusStore {
    pub fn new(n: usize) -> Self {
        Self(Arc::new(RwLock::new(vec![ServiceStatus::default(); n])))
    }
    pub fn snapshot(&self) -> Vec<ServiceStatus> {
        self.0.read().map(|v| v.clone()).unwrap_or_default()
    }
    fn set(&self, i: usize, s: ServiceStatus) {
        if let Ok(mut v) = self.0.write() {
            if let Some(slot) = v.get_mut(i) {
                *slot = s;
            }
        }
    }
}

pub fn spawn_probe(services: Vec<Service>, interval_secs: u64, store: StatusStore) {
    tokio::spawn(async move {
        let interval = Duration::from_secs(interval_secs.max(2));
        loop {
            let mut tasks = Vec::new();
            for (i, svc) in services.iter().enumerate() {
                let store = store.clone();
                let svc = svc.clone();
                tasks.push(tokio::spawn(async move {
                    let st = probe(&svc.url).await;
                    store.set(i, st);
                }));
            }
            for t in tasks {
                let _ = t.await;
            }
            tokio::time::sleep(interval).await;
        }
    });
}

/// Grava a cada minuto um bitmask com o estado dos serviços (bit i = serviço i no ar).
pub fn spawn_uptime_logger(store: StatusStore) {
    tokio::spawn(async move {
        loop {
            tokio::time::sleep(Duration::from_secs(60)).await;
            let snap = store.snapshot();
            let mut mask: u64 = 0;
            let mut any = false;
            for (i, st) in snap.iter().enumerate() {
                if i >= 63 {
                    break;
                }
                match st.up {
                    Some(true) => {
                        mask |= 1u64 << i;
                        any = true;
                    }
                    Some(false) => any = true,
                    None => {}
                }
            }
            if !any {
                continue;
            }
            let ts = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|d| d.as_secs())
                .unwrap_or(0);
            let path = services_log_path();
            if let Some(dir) = path.parent() {
                let _ = std::fs::create_dir_all(dir);
            }
            if let Ok(mut f) = std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(&path)
            {
                let _ = f.write_all(format!("{ts},{mask}\n").as_bytes());
                let _ = f.sync_data();
            }
            trim_lines(&path, 15000);
        }
    });
}

fn services_log_path() -> std::path::PathBuf {
    let base = std::env::var("XDG_DATA_HOME")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|_| {
            let home = std::env::var("HOME").unwrap_or_else(|_| "/tmp".into());
            std::path::PathBuf::from(home).join(".local/share")
        });
    base.join("mirante").join("services.csv")
}

fn trim_lines(path: &std::path::Path, max: usize) {
    let Ok(text) = std::fs::read_to_string(path) else {
        return;
    };
    let lines: Vec<&str> = text.lines().collect();
    if lines.len() <= max {
        return;
    }
    let keep = &lines[lines.len() - max..];
    let _ = std::fs::write(path, keep.join("\n") + "\n");
}

/// Disponibilidade (24h e 7d) por serviço. `remote[i]` = serviço monitorado.
pub fn uptime_stats(remote: &[bool]) -> Vec<(Option<f32>, Option<f32>)> {
    let n = remote.len();
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let start24 = now.saturating_sub(86_400);
    let start7 = now.saturating_sub(7 * 86_400);
    let mut tot24 = vec![0u32; n];
    let mut up24 = vec![0u32; n];
    let mut tot7 = vec![0u32; n];
    let mut up7 = vec![0u32; n];
    if let Ok(text) = std::fs::read_to_string(services_log_path()) {
        for line in text.lines() {
            let mut it = line.split(',');
            let (Some(ts), Some(mask)) = (it.next(), it.next()) else {
                continue;
            };
            let (Ok(ts), Ok(mask)) = (ts.parse::<u64>(), mask.parse::<u64>()) else {
                continue;
            };
            if ts < start7 {
                continue;
            }
            for (i, is_remote) in remote.iter().enumerate() {
                if !*is_remote || i >= 63 {
                    continue;
                }
                let up = (mask >> i) & 1 == 1;
                if ts >= start7 {
                    tot7[i] += 1;
                    if up {
                        up7[i] += 1;
                    }
                }
                if ts >= start24 {
                    tot24[i] += 1;
                    if up {
                        up24[i] += 1;
                    }
                }
            }
        }
    }
    (0..n)
        .map(|i| {
            let p24 = if tot24[i] > 0 {
                Some((up24[i] as f32 / tot24[i] as f32) * 100.0)
            } else {
                None
            };
            let p7 = if tot7[i] > 0 {
                Some((up7[i] as f32 / tot7[i] as f32) * 100.0)
            } else {
                None
            };
            (p24, p7)
        })
        .collect()
}

/// Verificação simples: conecta no host:porta da URL (TCP).
pub async fn probe(url: &str) -> ServiceStatus {
    let Some((host, port)) = parse_host_port(url) else {
        return ServiceStatus::default();
    };
    let start = Instant::now();
    let ok = tokio::time::timeout(
        Duration::from_secs(3),
        TcpStream::connect((host.as_str(), port)),
    )
    .await
    .map(|r| r.is_ok())
    .unwrap_or(false);
    let ms = start.elapsed().as_millis() as u32;
    ServiceStatus {
        up: Some(ok),
        ms: if ok { Some(ms) } else { None },
        checked: SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .ok()
            .map(|d| d.as_secs()),
        up24: None,
        up7: None,
        container_state: None,
    }
}

fn parse_host_port(url: &str) -> Option<(String, u16)> {
    let (scheme, rest) = url.split_once("://")?;
    let default_port = match scheme {
        "http" | "ws" => 80,
        "https" | "wss" => 443,
        _ => return None,
    };
    let authority = rest.split('/').next().unwrap_or("");
    if authority.is_empty() || authority.contains('@') {
        return None;
    }
    // IPv6: [::1]:8080
    if let Some(inner) = authority.strip_prefix('[') {
        let (host, after) = inner.split_once(']')?;
        let port = after
            .strip_prefix(':')
            .and_then(|p| p.parse().ok())
            .unwrap_or(default_port);
        return Some((host.to_string(), port));
    }
    match authority.rsplit_once(':') {
        Some((host, port)) if !host.is_empty() => Some((host.to_string(), port.parse().ok()?)),
        _ => Some((authority.to_string(), default_port)),
    }
}
