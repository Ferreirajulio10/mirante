use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Debug, Deserialize, Serialize, Clone)]
pub struct Config {
    #[serde(default)]
    pub server: Server,
    #[serde(default)]
    pub auth: Auth,
    #[serde(default)]
    pub services: Vec<Service>,
    #[serde(default)]
    pub terminal: Terminal,
    #[serde(default)]
    pub docker: Docker,
}

#[derive(Debug, Deserialize, Serialize, Clone)]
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
    /// Mostrar o card de sistema (métricas e gráficos).
    #[serde(default = "default_true")]
    pub system: bool,
    /// Quais gráficos mostrar: cpu, mem, load, net.
    #[serde(default = "default_charts")]
    pub charts: Vec<String>,
}

#[derive(Debug, Deserialize, Serialize, Clone, Default)]
pub struct Auth {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub user: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub password: Option<String>,
    /// Usa a senha do próprio usuário do sistema (PAM via unix_chkpwd), como o Cockpit.
    #[serde(default)]
    pub pam: bool,
}

#[derive(Debug, Deserialize, Serialize, Clone)]
pub struct Service {
    pub name: String,
    pub url: String,
    #[serde(default)]
    pub description: String,
    /// Nome de um ícone pixel (diamond, terminal, ...) ou texto curto.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon: Option<String>,
    /// Seção em que o serviço aparece (padrão: "Serviços").
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub group: Option<String>,
    /// Nome do contêiner Docker associado (mostra o estado no card).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub container: Option<String>,
}

#[derive(Debug, Deserialize, Serialize, Clone, Default)]
pub struct Docker {
    /// Mostrar o widget de contêineres do Docker.
    #[serde(default)]
    pub enabled: bool,
    /// Caminho do socket do Docker.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub socket: Option<String>,
}

#[derive(Debug, Deserialize, Serialize, Clone)]
pub struct Terminal {
    /// Shell executado nos terminais web.
    #[serde(default = "default_shell")]
    pub shell: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cwd: Option<String>,
}

fn default_bind() -> String {
    "127.0.0.1:8123".into()
}
fn default_title() -> String {
    "homelab".into()
}
fn default_theme() -> String {
    "grafite".into()
}
fn default_probe_secs() -> u64 {
    15
}
fn default_true() -> bool {
    true
}
fn default_charts() -> Vec<String> {
    vec![
        "cpu".to_string(),
        "mem".to_string(),
        "load".to_string(),
        "net".to_string(),
    ]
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
            system: true,
            charts: default_charts(),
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

impl Default for Config {
    fn default() -> Self {
        Self {
            server: Server::default(),
            auth: Auth::default(),
            services: Vec::new(),
            terminal: Terminal::default(),
            docker: Docker::default(),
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
            docker: Docker::default(),
        })
    }

    pub fn auth_enabled(&self) -> bool {
        self.auth.user.is_some() && (self.auth.pam || self.auth.password.is_some())
    }

    pub fn docker_socket(&self) -> String {
        self.docker
            .socket
            .clone()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| "/var/run/docker.sock".to_string())
    }

    /// Grava a config de forma atômica (tmp + sync + rename).
    pub fn save(&self, path: &Path) -> Result<(), String> {
        let text = toml::to_string_pretty(self).map_err(|e| format!("serializando: {e}"))?;
        let tmp = path.with_extension("toml.tmp");
        std::fs::write(&tmp, text).map_err(|e| format!("gravando {}: {e}", tmp.display()))?;
        if let Ok(f) = std::fs::File::open(&tmp) {
            let _ = f.sync_all();
        }
        std::fs::rename(&tmp, path).map_err(|e| format!("renomeando {}: {e}", path.display()))?;
        Ok(())
    }
}
