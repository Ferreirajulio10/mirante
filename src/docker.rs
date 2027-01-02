//! Cliente mínimo da API do Docker sobre o socket unix (sem dependências).
//! Usado pelo widget de contêineres.

use serde_json::json;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::UnixStream;

pub async fn containers(socket: &str) -> Result<Vec<serde_json::Value>, String> {
    let body = http_get(socket, "/containers/json?all=1").await?;
    let arr: Vec<serde_json::Value> =
        serde_json::from_str(&body).map_err(|e| format!("json: {e}"))?;
    let mut out = Vec::new();
    for c in arr {
        let id = c.get("Id").and_then(|v| v.as_str()).unwrap_or("");
        let name = c
            .get("Names")
            .and_then(|v| v.as_array())
            .and_then(|a| a.first())
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim_start_matches('/')
            .to_string();
        let image = c.get("Image").and_then(|v| v.as_str()).unwrap_or("").to_string();
        let state = c.get("State").and_then(|v| v.as_str()).unwrap_or("unknown").to_string();
        let status = c.get("Status").and_then(|v| v.as_str()).unwrap_or("").to_string();
        let (mut cpu, mut mem, mut mem_limit) = (0f64, 0u64, 0u64);
        if state == "running" && !id.is_empty() {
            if let Ok(sb) = http_get(socket, &format!("/containers/{id}/stats?stream=false")).await {
                if let Ok(st) = serde_json::from_str::<serde_json::Value>(&sb) {
                    cpu = cpu_pct(&st);
                    mem = st["memory_stats"]["usage"].as_u64().unwrap_or(0);
                    mem_limit = st["memory_stats"]["limit"].as_u64().unwrap_or(0);
                }
            }
        }
        out.push(json!({
            "name": name,
            "image": image,
            "state": state,
            "status": status,
            "cpu": cpu,
            "mem": mem,
            "mem_limit": mem_limit,
        }));
    }
    Ok(out)
}

fn cpu_pct(st: &serde_json::Value) -> f64 {
    let cpu_total = st["cpu_stats"]["cpu_usage"]["total_usage"].as_f64().unwrap_or(0.0);
    let pre_total = st["precpu_stats"]["cpu_usage"]["total_usage"].as_f64().unwrap_or(0.0);
    let sys = st["cpu_stats"]["system_cpu_usage"].as_f64().unwrap_or(0.0);
    let pre_sys = st["precpu_stats"]["system_cpu_usage"].as_f64().unwrap_or(0.0);
    let ncpu = st["cpu_stats"]["online_cpus"]
        .as_f64()
        .or_else(|| {
            st["cpu_stats"]["cpu_usage"]["percpu_usage"]
                .as_array()
                .map(|a| a.len() as f64)
        })
        .unwrap_or(1.0);
    let cpu_d = cpu_total - pre_total;
    let sys_d = sys - pre_sys;
    if sys_d > 0.0 && cpu_d >= 0.0 {
        (cpu_d / sys_d) * ncpu * 100.0
    } else {
        0.0
    }
}

async fn http_get(socket: &str, path: &str) -> Result<String, String> {
    let mut s = UnixStream::connect(socket)
        .await
        .map_err(|e| format!("socket {socket}: {e}"))?;
    let req = format!("GET {path} HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n");
    s.write_all(req.as_bytes()).await.map_err(|e| e.to_string())?;
    let mut buf = Vec::new();
    s.read_to_end(&mut buf).await.map_err(|e| e.to_string())?;
    let text = String::from_utf8_lossy(&buf).to_string();
    let (head, body) = text.split_once("\r\n\r\n").ok_or("resposta inválida")?;
    if head
        .to_ascii_lowercase()
        .contains("transfer-encoding: chunked")
    {
        Ok(dechunk(body))
    } else {
        Ok(body.to_string())
    }
}

fn dechunk(body: &str) -> String {
    let mut out = String::new();
    let mut rest = body;
    loop {
        let Some((size_hex, after)) = rest.split_once("\r\n") else {
            break;
        };
        let size = usize::from_str_radix(size_hex.trim(), 16).unwrap_or(0);
        if size == 0 {
            break;
        }
        let take = size.min(after.len());
        out.push_str(&after[..take]);
        if after.len() < take + 2 {
            break;
        }
        rest = &after[take + 2..];
    }
    out
}
