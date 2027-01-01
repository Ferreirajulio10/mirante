use serde::Deserialize;
use std::path::{Path, PathBuf};

#[derive(Debug, Deserialize, Clone)]
pub struct Config {
    #[serde(default)]
    pub server: Server,
    #[serde(default)]
    pub auth: Auth,
    #[serde(default)]
    pub services: Vec<Service>,
    #[serde(default)]
    pub terminal: Terminal,
}

#[derive(Debug, Deserialize, Clone)]
pub struct Server {
    #[serde(default = "default_bind")]
    pub bind: String,
    #[serde(default = "default_title")]
    pub title: String,
    #[serde(default = "default_theme")]
    pub theme: String,
    /// Intervalo (segundos) entre verificações de status dos serviços.
    #[serde(default = "default_probe_secs")]
    pub probe_secs: u64,
}

#[derive(Debug, Deserialize, Clone, Default)]
pub struct Auth {
    pub user: Option<String>,
    pub password: Option<String>,
}

#[derive(Debug, Deserialize, Clone)]
pub struct Service {
    pub name: String,
    pub url: String,
    #[serde(default)]
    pub description: String,
    /// Emoji ou texto curto exibido no lugar da inicial.
    #[serde(default)]
    pub icon: Option<String>,
    /// Seção em que o serviço aparece (padrão: "Serviços").
    #[serde(default)]
    pub group: Option<String>,
}

#[derive(Debug, Deserialize, Clone)]
pub struct Terminal {
    /// Shell executado nos terminais web.
    #[serde(default = "default_shell")]
    pub shell: String,
    #[serde(default)]
    pub cwd: Option<String>,
}

fn default_bind() -> String {
    "127.0.0.1:8123".into()
}
fn default_title() -> String {
    "homelab".into()
}
fn default_theme() -> String {
    "meia-noite".into()
}
fn default_probe_secs() -> u64 {
    15
}
fn default_shell() -> String {
    std::env::var("SHELL").unwrap_or_else(|_| "/bin/bash".into())
}

impl Default for Server {
    fn default() -> Self {
        Self {
            bind: default_bind(),
            title: default_title(),
            theme: default_theme(),
            probe_secs: default_probe_secs(),
        }
    }
}
impl Default for Terminal {
    fn default() -> Self {
        Self {
            shell: default_shell(),
            cwd: None,
        }
    }
}

impl Config {
    pub fn load(explicit: Option<&Path>) -> Result<Self, String> {
        let candidates: Vec<PathBuf> = match explicit {
            Some(p) => vec![p.to_path_buf()],
            None => {
                let mut v = Vec::new();
                if let Ok(p) = std::env::var("MIRANTE_CONFIG") {
                    v.push(PathBuf::from(p));
                }
                v.push(PathBuf::from("mirante.toml"));
                v.push(PathBuf::from("config.toml"));
                v
            }
        };
        for path in &candidates {
            if path.exists() {
                let text = std::fs::read_to_string(path)
                    .map_err(|e| format!("lendo {}: {e}", path.display()))?;
                let cfg: Config = toml::from_str(&text)
                    .map_err(|e| format!("parseando {}: {e}", path.display()))?;
                return Ok(cfg);
            }
        }
        if explicit.is_some() {
            return Err(format!(
                "config não encontrado: {}",
                candidates[0].display()
            ));
        }
        Ok(Config {
            server: Server::default(),
            auth: Auth::default(),
            services: Vec::new(),
            terminal: Terminal::default(),
        })
    }

    pub fn auth_enabled(&self) -> bool {
        self.auth.user.is_some() && self.auth.password.is_some()
    }
}
