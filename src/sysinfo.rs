//! Informações do sistema lidas de /proc, /sys e statvfs, com histórico
//! persistido em CSV (uma amostra por minuto, até ~10 dias) — no espírito do
//! Beszel: CPU, memória (com buffers/cache), disco, I/O de disco, rede, carga,
//! temperatura e uptime.

use serde::Serialize;
use std::io::Write;
use std::sync::{Arc, RwLock};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

#[derive(Clone, Default, Serialize)]
pub struct SysSnapshot {
    pub hostname: String,
    pub kernel: String,
    pub cores: usize,
    pub uptime_s: u64,
    pub load: [f32; 3],
    pub cpu_pct: u8,
    pub mem_used_kb: u64,
    pub mem_total_kb: u64,
    pub mem_cache_kb: u64,
    pub disk_used_b: u64,
    pub disk_total_b: u64,
    pub disk_avail_b: u64,
    pub disk_r_bps: u64,
    pub disk_w_bps: u64,
    pub net_rx_bps: u64,
    pub net_tx_bps: u64,
    pub temp_c: Option<i32>,
    /// Histórico recente em memória (últimas ~80 amostras de 3 s, 0–100).
    pub cpu_hist: Vec<u8>,
    pub mem_hist: Vec<u8>,
}

const HIST: usize = 80;

#[derive(Clone, Default)]
pub struct SysStore(Arc<RwLock<SysSnapshot>>);

impl SysStore {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn snapshot(&self) -> SysSnapshot {
        self.0.read().map(|s| s.clone()).unwrap_or_default()
    }
    fn set(&self, s: SysSnapshot) {
        if let Ok(mut w) = self.0.write() {
            let mut cpu_hist = std::mem::take(&mut w.cpu_hist);
            cpu_hist.push(s.cpu_pct);
            let cut = cpu_hist.len().saturating_sub(HIST);
            cpu_hist.drain(0..cut);
            let mut mem_hist = std::mem::take(&mut w.mem_hist);
            let mem_pct = if s.mem_total_kb > 0 {
                (s.mem_used_kb.saturating_mul(100) / s.mem_total_kb).min(100) as u8
            } else {
                0
            };
            mem_hist.push(mem_pct);
            let cut = mem_hist.len().saturating_sub(HIST);
            mem_hist.drain(0..cut);
            *w = SysSnapshot {
                cpu_hist,
                mem_hist,
                ..s
            };
        }
    }
}

pub fn history_path() -> std::path::PathBuf {
    let base = std::env::var("XDG_DATA_HOME")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|_| {
            let home = std::env::var("HOME").unwrap_or_else(|_| "/tmp".into());
            std::path::PathBuf::from(home).join(".local/share")
        });
    base.join("mirante").join("history.csv")
}

pub fn spawn_sampler(store: SysStore, every_secs: u64) {
    std::thread::spawn(move || {
        let mut prev = cpu_times();
        let mut prev_net: Option<(u64, u64)> = None;
        let mut prev_io: Option<(u64, u64)> = None;
        let mut last_written: u64 = 0;
        let mut last_sample = std::time::Instant::now();
        loop {
            std::thread::sleep(Duration::from_secs(every_secs.max(1)));
            let now_mono = std::time::Instant::now();
            let dt = now_mono.duration_since(last_sample).as_secs_f64().max(0.5);
            last_sample = now_mono;

            let now = cpu_times();
            let net_now = net_bytes();
            let io_now = io_bytes();
            let mut s = collect(prev.zip(now));

            if let (Some(a), Some(b)) = (prev_net, net_now) {
                s.net_rx_bps = ((b.0.saturating_sub(a.0)) as f64 / dt) as u64;
                s.net_tx_bps = ((b.1.saturating_sub(a.1)) as f64 / dt) as u64;
            }
            if let (Some(a), Some(b)) = (prev_io, io_now) {
                s.disk_r_bps = (((b.0.saturating_sub(a.0)) * 512) as f64 / dt) as u64;
                s.disk_w_bps = (((b.1.saturating_sub(a.1)) * 512) as f64 / dt) as u64;
            }
            prev = now;
            prev_net = net_now;
            prev_io = io_now;

            // grava uma linha por minuto no histórico persistente
            let now_s = unix_now();
            if now_s.saturating_sub(last_written) >= 60 {
                last_written = now_s;
                append_history(&s, now_s);
            }

            store.set(s);
        }
    });
}

fn unix_now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn append_history(s: &SysSnapshot, ts: u64) {
    let path = history_path();
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let line = format!(
        "{ts},{},{},{},{},{},{},{},{},{},{},{:.2},{:.2},{:.2},{},{}\n",
        s.cpu_pct,
        s.mem_used_kb,
        s.mem_total_kb,
        s.mem_cache_kb,
        s.disk_used_b,
        s.disk_total_b,
        s.disk_r_bps,
        s.disk_w_bps,
        s.net_rx_bps,
        s.net_tx_bps,
        s.load[0],
        s.load[1],
        s.load[2],
        s.temp_c.map(|t| t.to_string()).unwrap_or_default(),
        s.uptime_s
    );
    if let Ok(mut f) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&path)
    {
        let _ = f.write_all(line.as_bytes());
        let _ = f.sync_data();
    }
    trim_history(&path, 15000);
}

/// Mantém só as últimas `max` linhas do CSV.
fn trim_history(path: &std::path::Path, max: usize) {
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

/// Lê o histórico e agrega em ~60 pontos dentro da janela `secs`.
/// Devolve JSON com séries alinhadas.
pub fn history_json(secs: u64) -> String {
    #[derive(Default, Clone)]
    struct Bucket {
        n: u32,
        t: u64,
        cpu: f64,
        mem: f64,
        disk: f64,
        dio_r: f64,
        dio_w: f64,
        net_rx: f64,
        net_tx: f64,
        load1: f64,
        load5: f64,
        load15: f64,
    }
    let now = unix_now();
    let start = now.saturating_sub(secs);
    let mut buckets: Vec<Bucket> = Vec::new();
    let bucket_secs = (secs / 60).max(60);
    if let Ok(text) = std::fs::read_to_string(history_path()) {
        for line in text.lines() {
            let f: Vec<&str> = line.split(',').collect();
            if f.len() < 16 {
                continue;
            }
            let Ok(ts) = f[0].parse::<u64>() else { continue };
            if ts < start {
                continue;
            }
            let pf = |i: usize| f[i].parse::<f64>().unwrap_or(0.0);
            let idx = (ts - start) / bucket_secs;
            if buckets.len() <= idx as usize {
                buckets.resize_with(idx as usize + 1, Bucket::default);
            }
            let b = &mut buckets[idx as usize];
            b.n += 1;
            b.t = ts;
            b.cpu += pf(1);
            let total = pf(3);
            b.mem += if total > 0.0 { pf(2) * 100.0 / total } else { 0.0 };
            let dtot = pf(6);
            b.disk += if dtot > 0.0 { pf(5) * 100.0 / dtot } else { 0.0 };
            b.dio_r += pf(7);
            b.dio_w += pf(8);
            b.net_rx += pf(9);
            b.net_tx += pf(10);
            b.load1 += pf(11);
            b.load5 += pf(12);
            b.load15 += pf(13);
        }
    }
    let mut t = Vec::new();
    let mut cpu = Vec::new();
    let mut mem = Vec::new();
    let mut disk = Vec::new();
    let mut dio_r = Vec::new();
    let mut dio_w = Vec::new();
    let mut net_rx = Vec::new();
    let mut net_tx = Vec::new();
    let mut load1 = Vec::new();
    let mut load5 = Vec::new();
    let mut load15 = Vec::new();
    for b in &buckets {
        if b.n == 0 {
            continue;
        }
        let n = b.n as f64;
        t.push(b.t);
        cpu.push(round1(b.cpu / n));
        mem.push(round1(b.mem / n));
        disk.push(round1(b.disk / n));
        dio_r.push((b.dio_r / n).round() as u64);
        dio_w.push((b.dio_w / n).round() as u64);
        net_rx.push((b.net_rx / n).round() as u64);
        net_tx.push((b.net_tx / n).round() as u64);
        load1.push(round1(b.load1 / n));
        load5.push(round1(b.load5 / n));
        load15.push(round1(b.load15 / n));
    }
    format!(
        "{{\"t\":{},\"cpu\":{},\"mem\":{},\"disk\":{},\"dio_r\":{},\"dio_w\":{},\"net_rx\":{},\"net_tx\":{},\"load1\":{},\"load5\":{},\"load15\":{}}}",
        join(&t.iter().map(|v| v.to_string()).collect::<Vec<_>>()),
        join(&cpu.iter().map(|v| fmt1(*v)).collect::<Vec<_>>()),
        join(&mem.iter().map(|v| fmt1(*v)).collect::<Vec<_>>()),
        join(&disk.iter().map(|v| fmt1(*v)).collect::<Vec<_>>()),
        join(&dio_r.iter().map(|v| v.to_string()).collect::<Vec<_>>()),
        join(&dio_w.iter().map(|v| v.to_string()).collect::<Vec<_>>()),
        join(&net_rx.iter().map(|v| v.to_string()).collect::<Vec<_>>()),
        join(&net_tx.iter().map(|v| v.to_string()).collect::<Vec<_>>()),
        join(&load1.iter().map(|v| fmt1(*v)).collect::<Vec<_>>()),
        join(&load5.iter().map(|v| fmt1(*v)).collect::<Vec<_>>()),
        join(&load15.iter().map(|v| fmt1(*v)).collect::<Vec<_>>()),
    )
}

fn round1(v: f64) -> f64 {
    (v * 10.0).round() / 10.0
}
fn fmt1(v: f64) -> String {
    format!("{v:.1}")
}
fn join(parts: &[String]) -> String {
    format!("[{}]", parts.join(","))
}

/// cpu user nice system idle iowait irq softirq steal
fn cpu_times() -> Option<(u64, u64)> {
    let text = std::fs::read_to_string("/proc/stat").ok()?;
    let line = text.lines().next()?;
    let mut it = line.split_whitespace().skip(1).map(|v| v.parse::<u64>().ok());
    let (mut total, mut idle) = (0u64, 0u64);
    for (i, v) in it.by_ref().enumerate() {
        let v = v?;
        if i >= 8 {
            break;
        }
        total = total.saturating_add(v);
        if i == 3 || i == 4 {
            idle = idle.saturating_add(v);
        }
    }
    if total == 0 {
        None
    } else {
        Some((total, idle))
    }
}

fn collect(cpu: Option<((u64, u64), (u64, u64))>) -> SysSnapshot {
    let mut s = SysSnapshot {
        hostname: read_trim("/proc/sys/kernel/hostname").unwrap_or_default(),
        kernel: read_trim("/proc/sys/kernel/osrelease").unwrap_or_default(),
        cores: std::thread::available_parallelism()
            .map(|n| n.get())
            .unwrap_or(1),
        ..Default::default()
    };

    if let Ok(text) = std::fs::read_to_string("/proc/loadavg") {
        let v: Vec<f32> = text
            .split_whitespace()
            .take(3)
            .filter_map(|x| x.parse().ok())
            .collect();
        if v.len() == 3 {
            s.load = [v[0], v[1], v[2]];
        }
    }

    if let Some(up) = std::fs::read_to_string("/proc/uptime")
        .ok()
        .and_then(|t| t.split_whitespace().next().and_then(|v| v.parse::<f64>().ok()))
    {
        s.uptime_s = up as u64;
    }

    if let Some((total, idle)) = cpu {
        let (t0, i0) = total;
        let (t1, i1) = idle;
        let dt = t1.saturating_sub(t0);
        if dt > 0 {
            let used = dt.saturating_sub(i1.saturating_sub(i0));
            s.cpu_pct = ((used as f64 / dt as f64) * 100.0).round().clamp(0.0, 100.0) as u8;
        }
    }

    if let Some(text) = std::fs::read_to_string("/proc/meminfo").ok() {
        let (mut total, mut avail, mut buffers, mut cached) = (0u64, 0u64, 0u64, 0u64);
        for line in text.lines() {
            if let Some(v) = line.strip_prefix("MemTotal:") {
                total = kb(v);
            } else if let Some(v) = line.strip_prefix("MemAvailable:") {
                avail = kb(v);
            } else if let Some(v) = line.strip_prefix("Buffers:") {
                buffers = kb(v);
            } else if let Some(v) = line.strip_prefix("Cached:") {
                cached = kb(v);
            }
        }
        s.mem_total_kb = total;
        s.mem_used_kb = total.saturating_sub(avail);
        s.mem_cache_kb = buffers + cached;
    }

    if let Some((total, used, avail)) = disk_statvfs("/") {
        s.disk_total_b = total;
        s.disk_used_b = used;
        s.disk_avail_b = avail;
    }

    s.temp_c = thermal();
    s
}

fn read_trim(path: &str) -> Option<String> {
    std::fs::read_to_string(path)
        .ok()
        .map(|s| s.trim().to_string())
}

fn kb(rest: &str) -> u64 {
    rest.split_whitespace()
        .next()
        .and_then(|v| v.parse().ok())
        .unwrap_or(0)
}

/// Soma bytes recebidos e enviados de todas as interfaces exceto loopback.
fn net_bytes() -> Option<(u64, u64)> {
    let text = std::fs::read_to_string("/proc/net/dev").ok()?;
    let mut rx = 0u64;
    let mut tx = 0u64;
    for line in text.lines().skip(2) {
        let Some((name, rest)) = line.split_once(':') else {
            continue;
        };
        let name = name.trim();
        if name == "lo" {
            continue;
        }
        let f: Vec<&str> = rest.split_whitespace().collect();
        if f.len() >= 9 {
            rx = rx.saturating_add(f[0].parse().unwrap_or(0));
            tx = tx.saturating_add(f[8].parse().unwrap_or(0));
        }
    }
    Some((rx, tx))
}

/// Soma setores lidos/escritos dos discos físicos (setores de 512 bytes).
fn io_bytes() -> Option<(u64, u64)> {
    let text = std::fs::read_to_string("/proc/diskstats").ok()?;
    let mut r = 0u64;
    let mut w = 0u64;
    for line in text.lines() {
        let f: Vec<&str> = line.split_whitespace().collect();
        if f.len() < 10 {
            continue;
        }
        let name = f[2];
        let is_disk = ["sd", "nvme", "vd", "mmcblk", "hd"]
            .iter()
            .any(|p| name.starts_with(p))
            && !name.starts_with("sr");
        if !is_disk {
            continue;
        }
        r = r.saturating_add(f[5].parse().unwrap_or(0)); // setores lidos
        w = w.saturating_add(f[9].parse().unwrap_or(0)); // setores escritos
    }
    Some((r, w))
}

/// (total, usado, disponível) em bytes. "Usado" não conta os blocos reservados.
fn disk_statvfs(path: &str) -> Option<(u64, u64, u64)> {
    use std::ffi::CString;
    let c = CString::new(path).ok()?;
    unsafe {
        let mut st: libc::statvfs = std::mem::zeroed();
        if libc::statvfs(c.as_ptr(), &mut st) != 0 {
            return None;
        }
        let fr = st.f_frsize as u64;
        let total = (st.f_blocks as u64).saturating_mul(fr);
        let free = (st.f_bfree as u64).saturating_mul(fr);
        let avail = (st.f_bavail as u64).saturating_mul(fr);
        Some((total, total.saturating_sub(free), avail))
    }
}

fn thermal() -> Option<i32> {
    for i in 0..8 {
        let p = format!("/sys/class/thermal/thermal_zone{i}/temp");
        if let Ok(t) = std::fs::read_to_string(&p) {
            if let Ok(v) = t.trim().parse::<i32>() {
                return Some(v / 1000);
            }
        }
    }
    None
}
