mod config;
mod crypto;
mod docker;
mod icons;
mod probe;
mod sysinfo;
mod term;
mod themes;
mod web;

use axum::routing::{get, post};
use axum::{middleware, Router};
use std::path::PathBuf;
use std::sync::{Arc, RwLock};

use config::Config;
use probe::StatusStore;
use sysinfo::SysStore;

#[derive(Clone)]
pub struct AppState {
    pub cfg: Arc<RwLock<Arc<Config>>>,
    pub cfg_path: Arc<PathBuf>,
    pub status: StatusStore,
    pub sys: SysStore,
    pub sessions: Arc<std::sync::Mutex<std::collections::HashMap<String, u64>>>,
}

impl AppState {
    pub fn cfg(&self) -> Arc<Config> {
        self.cfg
            .read()
            .map(|c| c.clone())
            .unwrap_or_else(|_| Arc::new(Config::default()))
    }
}

fn usage() {
    println!(
        "mirante {}\n\nUso: mirante [--config ARQUIVO] [--bind ENDEREÇO]\n\n  --config ARQUIVO  caminho do mirante.toml (padrão: ./mirante.toml ou $MIRANTE_CONFIG)\n  --bind ENDEREÇO    sobrescreve server.bind (ex.: 127.0.0.1:8123)\n  --version          mostra a versão\n\nLicença: GPL-3.0-or-later",
        env!("CARGO_PKG_VERSION")
    );
}

#[tokio::main]
async fn main() {
    let mut config_path: Option<PathBuf> = None;
    let mut bind_override: Option<String> = None;
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "-h" | "--help" => {
                usage();
                return;
            }
            "-V" | "--version" => {
                println!("mirante {}", env!("CARGO_PKG_VERSION"));
                return;
            }
            "-c" | "--config" => match args.next() {
                Some(p) => config_path = Some(PathBuf::from(p)),
                None => {
                    eprintln!("--config exige um caminho");
                    std::process::exit(2);
                }
            },
            "--bind" => match args.next() {
                Some(b) => bind_override = Some(b),
                None => {
                    eprintln!("--bind exige um endereço");
                    std::process::exit(2);
                }
            },
            other => {
                eprintln!("argumento desconhecido: {other}");
                usage();
                std::process::exit(2);
            }
        }
    }

    let mut cfg = match Config::load(config_path.as_deref()) {
        Ok(c) => c,
        Err(e) => {
            eprintln!("erro de configuração: {e}");
            std::process::exit(1);
        }
    };
    if let Some(b) = bind_override {
        cfg.server.bind = b;
    }
    let bind = cfg.server.bind.clone();
    let cfg_path = config_path.clone().unwrap_or_else(|| {
        let local = PathBuf::from("mirante.toml");
        if local.exists() {
            local
        } else {
            let home = std::env::var("HOME").unwrap_or_else(|_| ".".into());
            PathBuf::from(home).join(".config/mirante/mirante.toml")
        }
    });
    let cfg = Arc::new(cfg);

    let status = StatusStore::new(cfg.services.len());
    probe::spawn_probe(cfg.services.clone(), cfg.server.probe_secs, status.clone());
    probe::spawn_uptime_logger(status.clone());
    let sys = SysStore::new();
    sysinfo::spawn_sampler(sys.clone(), 3);

    let state = AppState {
        cfg: Arc::new(RwLock::new(cfg.clone())),
        cfg_path: Arc::new(cfg_path),
        status,
        sys,
        sessions: Arc::new(std::sync::Mutex::new(std::collections::HashMap::new())),
    };

    let app = Router::new()
        .route("/", get(web::dashboard))
        .route("/terminal", get(web::terminal_page))
        .route("/config", get(web::config_page))
        .route("/login", get(web::login_page))
        .route("/api/login", post(web::api_login))
        .route("/api/logout", post(web::api_logout))
        .route("/api/config", get(web::api_get_config).post(web::api_post_config))
        .route("/api/status", get(web::api_status))
        .route("/api/sys", get(web::api_sys))
        .route("/api/sys/history", get(web::api_sys_history))
        .route("/api/docker", get(web::api_docker))
        .route("/healthz", get(web::healthz))
        .route("/favicon.svg", get(web::favicon))
        .route("/static/{*path}", get(web::static_file))
        .route("/ws/term", get(term::ws_handler))
        .layer(middleware::from_fn_with_state(state.clone(), web::auth_mw))
        .with_state(state);

    let listener = match tokio::net::TcpListener::bind(&bind).await {
        Ok(l) => l,
        Err(e) => {
            eprintln!("não consegui escutar em {bind}: {e}");
            std::process::exit(1);
        }
    };
    eprintln!(
        "mirante {} em http://{bind} ({} serviço(s), tema padrão: {})",
        env!("CARGO_PKG_VERSION"),
        cfg.services.len(),
        cfg.server.theme
    );

    let shutdown = async {
        let ctrl_c = tokio::signal::ctrl_c();
        #[cfg(unix)]
        {
            let mut term =
                tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
                    .expect("signal handler");
            tokio::select! {
                _ = ctrl_c => {},
                _ = term.recv() => {},
            }
        }
        #[cfg(not(unix))]
        {
            let _ = ctrl_c.await;
        }
    };

    if let Err(e) = axum::serve(listener, app)
        .with_graceful_shutdown(shutdown)
        .await
    {
        eprintln!("erro no servidor: {e}");
        std::process::exit(1);
    }
}
