use axum::extract::{Path, Query, Request, State};
use axum::http::{header, HeaderValue, StatusCode};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use axum::Json;

use crate::themes::THEMES;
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

#[derive(serde::Deserialize, Default)]
pub struct DashQuery {
    pub theme: Option<String>,
    pub sys: Option<String>,
}

pub async fn dashboard(State(st): State<AppState>, Query(q): Query<DashQuery>) -> impl IntoResponse {
    let cfg = &st.cfg;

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

    // Duas variações em teste (escolher uma depois): faixa no topo ou card com gráficos.
    let mut sections = String::new();
    let strip = r#"<div class="sysbar">
  <div class="sb-item"><span class="sb-label">cpu</span><svg class="spark" id="spark-cpu" viewBox="0 0 80 20" preserveAspectRatio="none"></svg><span class="sb-val" id="sys-cpu">–</span><span class="sb-sub" id="sys-cores"></span></div>
  <div class="sb-item"><span class="sb-label">mem</span><svg class="spark" id="spark-mem" viewBox="0 0 80 20" preserveAspectRatio="none"></svg><span class="sb-val" id="sys-mem">–</span><span class="sb-sub" id="sys-mem-sub"></span></div>
  <div class="sb-item"><span class="sb-label">carga</span><span class="sb-val" id="sys-load">–</span></div>
  <span class="sb-extra"><span id="sys-extra"></span></span>
</div>"#;
    let card = r#"<section class="group"><h2>Sistema</h2><div class="syscard">
  <div class="sc-row"><span class="sc-label">cpu</span><svg class="spark" id="spark-cpu" viewBox="0 0 80 20" preserveAspectRatio="none"></svg><span class="sc-val" id="sys-cpu">–</span></div>
  <div class="sc-row"><span class="sc-label">memória</span><svg class="spark" id="spark-mem" viewBox="0 0 80 20" preserveAspectRatio="none"></svg><span class="sc-val" id="sys-mem">–</span></div>
  <div class="sc-foot"><span id="sys-extra"></span></div>
</div></section>"#;
    if q.sys.as_deref() == Some("card") {
        sections.push_str(card);
    } else {
        sections.push_str(strip);
    }
    let _ = &q.theme;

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
    Json(st.status.snapshot())
}

pub async fn api_sys(State(st): State<AppState>) -> impl IntoResponse {
    Json(st.sys.snapshot())
}

pub async fn healthz() -> &'static str {
    "ok"
}

pub async fn favicon() -> impl IntoResponse {
    (
        [(header::CONTENT_TYPE, "image/svg+xml")],
        crate::icons::logo_svg("#c9c2be"),
    )
}

pub async fn static_file(Path(path): Path<String>) -> Response {
    let (body, ct): (&'static [u8], &'static str) = match path.as_str() {
        "app.css" => (APP_CSS.as_bytes(), "text/css; charset=utf-8"),
        "app.js" => (APP_JS.as_bytes(), "text/javascript; charset=utf-8"),
        "vendor/xterm.js" => (XTERM_JS.as_bytes(), "text/javascript; charset=utf-8"),
        "vendor/xterm.css" => (XTERM_CSS.as_bytes(), "text/css; charset=utf-8"),
        "vendor/addon-fit.js" => (FIT_JS.as_bytes(), "text/javascript; charset=utf-8"),
        "vendor/fonts/tiny5.ttf" => (FONT_TINY5, "font/ttf"),
        "vendor/fonts/dotgothic16.ttf" => (FONT_DOTGOTHIC, "font/ttf"),
        _ => return StatusCode::NOT_FOUND.into_response(),
    };
    (
        [
            (header::CONTENT_TYPE, HeaderValue::from_static(ct)),
            (header::CACHE_CONTROL, HeaderValue::from_static("public, max-age=3600")),
        ],
        body,
    )
        .into_response()
}

pub async fn auth_mw(State(st): State<AppState>, req: Request, next: Next) -> Response {
    if !st.cfg.auth_enabled() || req.uri().path() == "/healthz" {
        return next.run(req).await;
    }
    let expected = format!(
        "Basic {}",
        b64(format!(
            "{}:{}",
            st.cfg.auth.user.as_deref().unwrap_or(""),
            st.cfg.auth.password.as_deref().unwrap_or("")
        )
        .as_bytes())
    );
    let ok = req
        .headers()
        .get(header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .map(|v| v == expected)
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

fn b64(input: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity((input.len() + 2) / 3 * 4);
    for chunk in input.chunks(3) {
        let b = [
            chunk[0],
            *chunk.get(1).unwrap_or(&0),
            *chunk.get(2).unwrap_or(&0),
        ];
        let n = ((b[0] as u32) << 16) | ((b[1] as u32) << 8) | b[2] as u32;
        out.push(T[((n >> 18) & 63) as usize] as char);
        out.push(T[((n >> 12) & 63) as usize] as char);
        out.push(if chunk.len() > 1 {
            T[((n >> 6) & 63) as usize] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            T[(n & 63) as usize] as char
        } else {
            '='
        });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base64_basico() {
        assert_eq!(b64(b""), "");
        assert_eq!(b64(b"f"), "Zg==");
        assert_eq!(b64(b"fo"), "Zm8=");
        assert_eq!(b64(b"foo"), "Zm9v");
        assert_eq!(b64(b"user:pass"), "dXNlcjpwYXNz");
    }

    #[test]
    fn escapa_html() {
        assert_eq!(esc("<a href=\"x\">"), "&lt;a href=&quot;x&quot;&gt;");
    }
}
