use axum::extract::{Path, Query, Request, State};
use axum::http::{header, HeaderValue, StatusCode};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use axum::Json;

use crate::themes::THEMES;
use std::sync::Arc;
use crate::AppState;

const DASHBOARD_HTML: &str = include_str!("../static/dashboard.html");
const TERMINAL_HTML: &str = include_str!("../static/terminal.html");
const APP_CSS: &str = include_str!("../static/app.css");
const APP_JS: &str = include_str!("../static/app.js");
const XTERM_JS: &str = include_str!("../static/vendor/xterm.js");
const XTERM_CSS: &str = include_str!("../static/vendor/xterm.css");
const FIT_JS: &str = include_str!("../static/vendor/addon-fit.js");
const FONT_TINY5: &[u8] = include_bytes!("../static/vendor/fonts/tiny5.ttf");
const FONT_DOTGOTHIC: &[u8] = include_bytes!("../static/vendor/fonts/dotgothic16.ttf");
const FONT_DEPARTURE: &[u8] = include_bytes!("../static/vendor/fonts/departure-mono.otf");
const CONFIG_HTML: &str = include_str!("../static/config.html");

pub async fn dashboard(State(st): State<AppState>) -> impl IntoResponse {
    let cfg = st.cfg();

    // Agrupa mantendo a ordem de aparição no config.
    let mut order: Vec<String> = Vec::new();
    let mut groups: std::collections::HashMap<String, Vec<(usize, &crate::config::Service)>> =
        std::collections::HashMap::new();
    for (i, svc) in cfg.services.iter().enumerate() {
        let g = svc
            .group
            .clone()
            .filter(|g| !g.trim().is_empty())
            .unwrap_or_else(|| "Serviços".to_string());
        if !groups.contains_key(&g) {
            order.push(g.clone());
        }
        groups.entry(g).or_default().push((i, svc));
    }

    // Dados do sistema (se ligado nas configurações): valores + gráficos escolhidos.
    let mut sections = String::new();
    if cfg.server.system {
        let mut figs = String::new();
        let all = [("cpu", "cpu", "c-cpu", "ch-cpu"), ("mem", "memória", "c-mem", "ch-mem"), ("load", "carga", "c-load", "ch-load"), ("net", "rede", "c-net", "ch-net")];
        for (key, label, bid, sid) in all {
            if cfg.server.charts.iter().any(|c| c == key) {
                figs.push_str(&format!(
                    r#"<figure><figcaption><span>{label}</span><b id="{bid}">–</b></figcaption><svg class="chart" id="{sid}" viewBox="0 0 80 24" preserveAspectRatio="none"></svg></figure>"#
                ));
            }
        }
        sections.push_str(&format!(
            r#"<section class="group"><h2>Sistema</h2>
<div class="syscard">
  <div class="sys-top">
    <div class="sys-kv"><span class="k">cpu</span><span class="v" id="sys-cpu">–</span></div>
    <div class="sys-kv"><span class="k">memória</span><span class="v" id="sys-mem">–</span></div>
    <div class="sys-kv"><span class="k">disco</span><span class="v" id="sys-disk">–</span><span class="s" id="sys-disk-sub"></span></div>
    <div class="sys-kv"><span class="k">carga</span><span class="v" id="sys-load">–</span></div>
  </div>
  <div class="sys-bar">
    <div class="ranges" role="group" aria-label="Período do histórico">
      <button class="rng" data-range="1h">1h</button>
      <button class="rng" data-range="12h">12h</button>
      <button class="rng" data-range="24h">24h</button>
      <button class="rng" data-range="1w">1w</button>
    </div>
    <span class="sc-foot" id="sys-extra"></span>
  </div>
  <div class="charts">{figs}</div>
</div></section>"#
        ));
    }

    if cfg.docker.enabled {
        sections.push_str(r#"<section class="group" id="docker-group"><h2>Contêineres</h2><div class="grid" id="docker-grid"></div><div class="docker-msg" id="docker-msg"></div></section>"#);
    }

    for g in &order {
        let mut cards = String::new();
        for (i, svc) in groups.get(g).map(|v| v.as_slice()).unwrap_or(&[]) {
            let icon_html = match svc.icon.as_deref().and_then(crate::icons::svg) {
                Some(svg) => svg,
                None => {
                    let letter = svc
                        .icon
                        .clone()
                        .unwrap_or_else(|| svc.name.chars().next().unwrap_or('?').to_uppercase().to_string());
                    format!(r#"<span class="glyph">{}</span>"#, esc(&letter))
                }
            };
            cards.push_str(&format!(
                r#"<a class="card" href="{url}" target="_blank" rel="noopener">
  <span class="badge">{icon}</span>
  <span class="info"><span class="card-name">{name}</span><span class="card-desc">{desc}</span><span class="card-meta" id="meta-{i}">&nbsp;</span></span>
  <span class="dot" id="dot-{i}" title="verificando…"></span>
</a>"#,
                url = esc(&svc.url),
                icon = icon_html,
                name = esc(&svc.name),
                desc = esc(&svc.description),
                i = i
            ));
        }
        sections.push_str(&format!(
            r#"<section class="group"><h2>{title}</h2><div class="grid">{cards}</div></section>"#,
            title = esc(g),
            cards = cards
        ));
    }
    if cfg.services.is_empty() {
        sections.push_str(r#"<div class="empty">Nenhum serviço configurado em <code>mirante.toml</code>.</div>"#);
    }

    let mut swatches = String::new();
    for (id, label) in THEMES {
        swatches.push_str(&format!(
            r#"<button class="sw" data-theme="{id}" title="{label}" aria-label="Tema {label}"></button>"#,
            id = id,
            label = label
        ));
    }

    let theme = if crate::themes::is_valid(&cfg.server.theme) {
        cfg.server.theme.clone()
    } else {
        "yami".to_string()
    };

    let html = DASHBOARD_HTML
        .replace("{{TITLE}}", &esc(&cfg.server.title))
        .replace("{{SERVICES}}", &sections)
        .replace("{{SWATCHES}}", &swatches)
        .replace("{{THEME}}", &theme)
        .replace("{{VERSION}}", env!("CARGO_PKG_VERSION"))
        .replace("{{TERMINAL}}", "/terminal")
        .replace("{{LOGO}}", &crate::icons::logo_svg("currentColor"));
    ([(header::CONTENT_TYPE, "text/html; charset=utf-8")], html)
}

pub async fn terminal_page() -> impl IntoResponse {
    (
        [(header::CONTENT_TYPE, "text/html; charset=utf-8")],
        TERMINAL_HTML.replace("{{LOGO}}", &crate::icons::logo_svg("currentColor")),
    )
}

pub async fn api_status(State(st): State<AppState>) -> impl IntoResponse {
    let mut arr = st.status.snapshot();
    let cfg = st.cfg();
    let remote: Vec<bool> = cfg
        .services
        .iter()
        .map(|s| s.url.contains("://"))
        .collect();
    let up = crate::probe::uptime_stats(&remote);
    for (i, st) in arr.iter_mut().enumerate() {
        if let Some((p24, p7)) = up.get(i) {
            st.up24 = *p24;
            st.up7 = *p7;
        }
    }
    if cfg.docker.enabled && cfg.services.iter().any(|s| s.container.is_some()) {
        if let Ok(list) = crate::docker::containers(&cfg.docker_socket()).await {
            for (i, svc) in cfg.services.iter().enumerate() {
                if let Some(cn) = &svc.container {
                    if let Some(c) = list.iter().find(|c| c["name"].as_str() == Some(cn.as_str())) {
                        if let Some(x) = arr.get_mut(i) {
                            x.container_state = c["state"].as_str().map(|s| s.to_string());
                        }
                    }
                }
            }
        }
    }
    Json(arr)
}

pub async fn api_sys(State(st): State<AppState>) -> impl IntoResponse {
    Json(st.sys.snapshot())
}

#[derive(serde::Deserialize)]
pub struct HistQuery {
    pub range: Option<String>,
}

pub async fn api_sys_history(Query(q): Query<HistQuery>) -> impl IntoResponse {
    let secs: u64 = match q.range.as_deref() {
        Some("12h") => 12 * 3600,
        Some("24h") => 24 * 3600,
        Some("1w") => 7 * 86_400,
        _ => 3600,
    };
    (
        [(header::CONTENT_TYPE, "application/json")],
        crate::sysinfo::history_json(secs),
    )
}

pub async fn api_docker(State(st): State<AppState>) -> impl IntoResponse {
    let cfg = st.cfg();
    if !cfg.docker.enabled {
        return Json(serde_json::json!({"enabled": false, "available": false, "containers": []}));
    }
    match crate::docker::containers(&cfg.docker_socket()).await {
        Ok(list) => Json(serde_json::json!({"enabled": true, "available": true, "containers": list})),
        Err(e) => Json(serde_json::json!({"enabled": true, "available": false, "error": e, "containers": []})),
    }
}

pub async fn healthz() -> &'static str {
    "ok"
}

pub async fn config_page() -> impl IntoResponse {
    (
        [(header::CONTENT_TYPE, "text/html; charset=utf-8")],
        CONFIG_HTML
            .replace("{{LOGO}}", &crate::icons::logo_svg("currentColor"))
            .replace("{{VERSION}}", env!("CARGO_PKG_VERSION")),
    )
}

#[derive(serde::Deserialize)]
pub struct ConfigForm {
    pub title: Option<String>,
    pub theme: Option<String>,
    pub system: Option<bool>,
    pub charts: Option<Vec<String>>,
    pub user: Option<String>,
    pub password: Option<String>,
    pub clear_auth: Option<bool>,
    pub pam: Option<bool>,
    pub auth: Option<bool>,
    pub docker: Option<bool>,
    pub docker_socket: Option<String>,
    pub services: Option<Vec<crate::config::Service>>,
}

pub async fn api_get_config(State(st): State<AppState>) -> impl IntoResponse {
    let cfg = st.cfg();
    let services: Vec<serde_json::Value> = cfg
        .services
        .iter()
        .map(|s| {
            serde_json::json!({
                "name": s.name,
                "url": s.url,
                "description": s.description,
                "icon": s.icon.clone().unwrap_or_default(),
                "group": s.group.clone().unwrap_or_default(),
                "container": s.container.clone().unwrap_or_default(),
            })
        })
        .collect();
    Json(serde_json::json!({
        "title": cfg.server.title,
        "theme": cfg.server.theme,
        "system": cfg.server.system,
        "charts": cfg.server.charts,
        "auth_user": cfg.auth.user.clone().unwrap_or_default(),
        "auth_enabled": cfg.auth_enabled(),
        "auth_pam": cfg.auth.pam,
        "docker": cfg.docker.enabled,
        "docker_socket": cfg.docker_socket(),
        "services": services,
    }))
}

pub async fn api_post_config(
    State(st): State<AppState>,
    Json(f): Json<ConfigForm>,
) -> impl IntoResponse {
    let mut cfg = (*st.cfg()).clone();
    if let Some(t) = f.title {
        let t = t.trim().to_string();
        if !t.is_empty() {
            cfg.server.title = t;
        }
    }
    if let Some(t) = f.theme {
        if crate::themes::is_valid(&t) {
            cfg.server.theme = t;
        }
    }
    if let Some(s) = f.system {
        cfg.server.system = s;
    }
    if let Some(ch) = f.charts {
        cfg.server.charts = ch
            .into_iter()
            .filter(|c| ["cpu", "mem", "load", "net"].contains(&c.as_str()))
            .collect();
    }
    if f.clear_auth.unwrap_or(false) || f.auth == Some(false) {
        cfg.auth.user = None;
        cfg.auth.password = None;
        cfg.auth.pam = false;
    }
    if let Some(u) = f.user {
        let u = u.trim().to_string();
        if !u.is_empty() {
            cfg.auth.user = Some(u);
        }
    }
    if let Some(p) = f.password {
        if !p.is_empty() {
            cfg.auth.password = Some(p);
        }
    }
    if let Some(pam) = f.pam {
        cfg.auth.pam = pam;
        if pam {
            cfg.auth.password = None;
        }
    }
    if let Some(d) = f.docker {
        cfg.docker.enabled = d;
    }
    if let Some(sock) = f.docker_socket {
        let sock = sock.trim().to_string();
        cfg.docker.socket = if sock.is_empty() { None } else { Some(sock) };
    }
    if let Some(list) = f.services {
        let clean: Vec<crate::config::Service> = list
            .into_iter()
            .filter(|s| !s.name.trim().is_empty() && !s.url.trim().is_empty())
            .map(|s| crate::config::Service {
                name: s.name.trim().to_string(),
                url: s.url.trim().to_string(),
                description: s.description.trim().to_string(),
                icon: s.icon.filter(|i| !i.trim().is_empty()),
                group: s.group.filter(|g| !g.trim().is_empty()),
                container: s.container.filter(|c| !c.trim().is_empty()),
            })
            .collect();
        cfg.services = clean;
    }
    if f.auth == Some(true) {
        match cfg.auth.user.clone() {
            None => {
                return (
                    StatusCode::BAD_REQUEST,
                    Json(serde_json::json!({"ok": false, "error": "informe o usuário"})),
                );
            }
            Some(u) => {
                if cfg.auth.pam {
                    if !user_exists(&u) {
                        return (
                            StatusCode::BAD_REQUEST,
                            Json(serde_json::json!({"ok": false, "error": format!("usuário '{u}' não existe no sistema")})),
                        );
                    }
                    cfg.auth.password = None;
                } else if cfg.auth.password.is_none() {
                    return (
                        StatusCode::BAD_REQUEST,
                        Json(serde_json::json!({"ok": false, "error": "informe a senha"})),
                    );
                }
            }
        }
    }
    if cfg.auth.pam && cfg.auth.user.is_none() && f.auth != Some(false) && !f.clear_auth.unwrap_or(false) {
        return (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({"ok": false, "error": "informe o usuário do sistema para o PAM"})),
        );
    }
    match cfg.save(&st.cfg_path) {
        Ok(()) => {
            if let Ok(mut w) = st.cfg.write() {
                *w = Arc::new(cfg);
            }
            (StatusCode::OK, Json(serde_json::json!({"ok": true})))
        }
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(serde_json::json!({"ok": false, "error": e})),
        ),
    }
}

pub async fn favicon() -> impl IntoResponse {
    (
        [(header::CONTENT_TYPE, "image/svg+xml")],
        crate::icons::logo_svg("#c9c2be"),
    )
}

pub async fn static_file(Path(path): Path<String>) -> Response {
    let (body, ct, cache): (&'static [u8], &'static str, &'static str) = match path.as_str() {
        // CSS/JS do app: sempre revalidar para mudanças aparecerem sem cache velho
        "app.css" => (APP_CSS.as_bytes(), "text/css; charset=utf-8", "no-cache"),
        "app.js" => (APP_JS.as_bytes(), "text/javascript; charset=utf-8", "no-cache"),
        "vendor/xterm.js" => (XTERM_JS.as_bytes(), "text/javascript; charset=utf-8", "public, max-age=3600"),
        "vendor/xterm.css" => (XTERM_CSS.as_bytes(), "text/css; charset=utf-8", "public, max-age=3600"),
        "vendor/addon-fit.js" => (FIT_JS.as_bytes(), "text/javascript; charset=utf-8", "public, max-age=3600"),
        "vendor/fonts/tiny5.ttf" => (FONT_TINY5, "font/ttf", "public, max-age=3600"),
        "vendor/fonts/dotgothic16.ttf" => (FONT_DOTGOTHIC, "font/ttf", "public, max-age=3600"),
        "vendor/fonts/departure-mono.otf" => (FONT_DEPARTURE, "font/otf", "public, max-age=3600"),
        _ => return StatusCode::NOT_FOUND.into_response(),
    };
    (
        [
            (header::CONTENT_TYPE, HeaderValue::from_static(ct)),
            (header::CACHE_CONTROL, HeaderValue::from_static(cache)),
        ],
        body,
    )
        .into_response()
}

pub async fn auth_mw(State(st): State<AppState>, req: Request, next: Next) -> Response {
    let cfg = st.cfg();
    if !cfg.auth_enabled() || req.uri().path() == "/healthz" {
        return next.run(req).await;
    }
    let ok = req
        .headers()
        .get(header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("Basic "))
        .map(|enc| {
            let decoded = b64_decode(enc).unwrap_or_default();
            let Some((u, p)) = decoded.split_once(':') else {
                return false;
            };
            let want_user = cfg.auth.user.as_deref().unwrap_or("");
            if u != want_user {
                return false;
            }
            if cfg.auth.pam {
                pam_check(u, p)
            } else {
                p == cfg.auth.password.as_deref().unwrap_or("")
            }
        })
        .unwrap_or(false);
    if ok {
        next.run(req).await
    } else {
        (
            StatusCode::UNAUTHORIZED,
            [(header::WWW_AUTHENTICATE, "Basic realm=\"mirante\"")],
            "autenticação necessária",
        )
            .into_response()
    }
}

pub fn esc(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}

fn user_exists(name: &str) -> bool {
    let Ok(text) = std::fs::read_to_string("/etc/passwd") else {
        return false;
    };
    text.lines().any(|l| l.split(':').next() == Some(name))
}

fn b64_decode(input: &str) -> Option<String> {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut rev = [255u8; 256];
    for (i, c) in T.iter().enumerate() {
        rev[*c as usize] = i as u8;
    }
    let mut out = Vec::new();
    let bytes: Vec<u8> = input.bytes().filter(|b| !b.is_ascii_whitespace()).collect();
    if bytes.is_empty() || bytes.len() % 4 != 0 {
        return None;
    }
    for chunk in bytes.chunks(4) {
        if chunk.len() < 4 {
            break;
        }
        let mut n = 0u32;
        let mut pad = 0;
        for (i, &c) in chunk.iter().enumerate() {
            if c == b'=' {
                pad += 1;
                continue;
            }
            let v = rev[c as usize];
            if v == 255 {
                return None;
            }
            n |= (v as u32) << (18 - 6 * i);
        }
        out.push(((n >> 16) & 0xff) as u8);
        if pad < 2 {
            out.push(((n >> 8) & 0xff) as u8);
        }
        if pad < 1 {
            out.push((n & 0xff) as u8);
        }
    }
    String::from_utf8(out).ok()
}

/// Confere a senha do usuário do sistema via unix_chkpwd (mesmo caminho do PAM).
fn pam_check(user: &str, pass: &str) -> bool {
    use std::io::Write;
    use std::process::{Command, Stdio};
    let Ok(mut ch) = Command::new("/sbin/unix_chkpwd")
        .arg(user)
        .arg("nonull")
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
    else {
        return false;
    };
    if let Some(mut stdin) = ch.stdin.take() {
        let _ = stdin.write_all(pass.as_bytes());
    }
    matches!(ch.wait(), Ok(st) if st.success())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base64_decode_basico() {
        assert_eq!(b64_decode("dXNlcjpwYXNz").as_deref(), Some("user:pass"));
        assert_eq!(b64_decode("Zm9v").as_deref(), Some("foo"));
        assert!(b64_decode("@@@").is_none());
    }

    #[test]
    fn escapa_html() {
        assert_eq!(esc("<a href=\"x\">"), "&lt;a href=&quot;x&quot;&gt;");
    }
}
