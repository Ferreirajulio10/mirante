//! Informações do sistema lidas direto de /proc e statvfs (sem dependências
//! pesadas). Amostradas em segundo plano a cada poucos segundos.

use serde::Serialize;
use std::sync::{Arc, RwLock};
use std::time::Duration;

#[derive(Clone, Default, Serialize)]
pub struct SysSnapshot {
    pub hostname: String,
    pub kernel: String,
    pub cores: usize,
    pub uptime_s: u64,
    pub load1: f32,
    pub cpu_pct: u8,
    pub mem_used_kb: u64,
    pub mem_total_kb: u64,
    pub disk_used_b: u64,
    pub disk_total_b: u64,
    pub temp_c: Option<i32>,
    /// Histórico recente (últimas ~80 amostras, 0–100).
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
                ((s.mem_used_kb.saturating_mul(100)) / s.mem_total_kb).min(100) as u8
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

pub fn spawn_sampler(store: SysStore, every_secs: u64) {
    std::thread::spawn(move || {
        let mut prev: Option<(u64, u64)> = cpu_times();
        loop {
            std::thread::sleep(Duration::from_secs(every_secs.max(1)));
            let now = cpu_times();
            let snap = collect(prev.zip(now));
            prev = now;
            store.set(snap);
        }
    });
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

    if let Some(load) = std::fs::read_to_string("/proc/loadavg")
        .ok()
        .and_then(|t| t.split_whitespace().next().and_then(|v| v.parse().ok()))
    {
        s.load1 = load;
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
        let mut total = 0u64;
        let mut avail = 0u64;
        for line in text.lines() {
            if let Some(v) = line.strip_prefix("MemTotal:") {
                total = kb(v);
            } else if let Some(v) = line.strip_prefix("MemAvailable:") {
                avail = kb(v);
            }
        }
        s.mem_total_kb = total;
        s.mem_used_kb = total.saturating_sub(avail);
    }

    if let Some((total, free)) = disk_statvfs("/") {
        s.disk_total_b = total;
        s.disk_used_b = total.saturating_sub(free);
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

fn disk_statvfs(path: &str) -> Option<(u64, u64)> {
    use std::ffi::CString;
    let c = CString::new(path).ok()?;
    unsafe {
        let mut st: libc::statvfs = std::mem::zeroed();
        if libc::statvfs(c.as_ptr(), &mut st) != 0 {
            return None;
        }
        let total = (st.f_blocks as u64).saturating_mul(st.f_frsize as u64);
        let free = (st.f_bavail as u64).saturating_mul(st.f_frsize as u64);
        Some((total, free))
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
