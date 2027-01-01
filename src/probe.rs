use serde::Serialize;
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
