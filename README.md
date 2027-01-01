# mirante

Painel de serviços do homelab com terminal web integrado. Um único binário em
Rust: uma página com os cards dos seus serviços (indicador online/offline) e um
terminal no navegador (PTY + WebSocket + xterm.js).

Nascido para substituir, no homelab do Júlio, a dupla **Homepage** (dashboard) +
**ttyd** (terminal web) por um serviço só, pequeno e com temas.

Visual pixelado monocromático inspirado no [yami](https://github.com/Trendorin/yami)
(MIT, Trendorin): paleta grafite + uma cor de acento, cantos retos, sombras duras
e fontes pixel (Tiny5 e DotGothic16, OFL 1.1 — em `static/vendor/fonts/`). A
homepage também mostra informações do sistema (CPU, memória, disco, carga,
uptime) lidas de `/proc` e `statvfs`.

## Estado

MVP (v0.1.0): painel, terminal, temas, verificação de status por TCP, Basic
Auth opcional. Ainda **não** tem widgets de Docker nem integrações — a ideia é
crescer aos poucos, só com o que for realmente usado.

## Licença

**GPL-3.0-or-later** — compatível com o projeto de base:
[Homepage](https://github.com/gethomepage/homepage) (GPL-3.0) e
[ttyd](https://github.com/tsl0922/ttyd) (MIT). O emulador de terminal no
navegador é o [xterm.js](https://github.com/xtermjs/xterm.js) (MIT), incluído em
`static/vendor/`.

## Build

Requisitos: toolchain Rust (rustup) e um linker C — `gcc`/`cc` (`build-essential`)
ou, sem root, `zig cc` (ex.: `CC=/caminho/zigcc CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_LINKER=/caminho/zigcc cargo build`).

## Uso

```bash
cp config.example.toml mirante.toml   # edite os serviços
cargo build --release
./target/release/mirante --config mirante.toml
# http://127.0.0.1:8123
```

Opções: `--config ARQUIVO`, `--bind ENDEREÇO`, `--version`, `--help`.

### Configuração (`mirante.toml`)

- `[server]` — `bind` (padrão `127.0.0.1:8123`), `title`, `theme`
  (`yami` | `ambar` | `verde` | `azul` | `violeta` | `papel`), `probe_secs`.
- `[auth]` — `user`/`password` para Basic Auth. Opcional: sem isso, escute só em
  `127.0.0.1` e exponha pela fronteira do Tailscale.
- `[terminal]` — `shell` (padrão `$SHELL`) e `cwd` (padrão `$HOME`).
- `[[services]]` — `name`, `url`, `description`, `icon` (nome de um ícone pixel:
  `diamond`, `gear`, `terminal`, `server`, `globe`, `cpu`, `disk`, `folder`,
  `shield`, `link`, `bolt`, `monitor`; qualquer outro texto vira inicial),
  `group` (seção; padrão `Serviços`). URLs relativas (ex.: `/terminal`) não são
  sondadas. `?theme=<id>` na URL testa um tema sem mexer no padrão.

### Temas

Seis temas embutidos (`static/app.css`), todos sobre o mesmo grafite: `yami`
(vermelho), `ambar`, `verde`, `azul`, `violeta` e `papel` (claro). O seletor
fica no topo do painel; a escolha vai para o `localStorage` do navegador e o
padrão vem de `server.theme`.

## Deploy (systemd do usuário + Tailscale)

```bash
install -Dm755 target/release/mirante ~/.local/bin/mirante
install -Dm644 mirante.toml ~/.config/mirante/mirante.toml
install -Dm644 deploy/mirante.service ~/.config/systemd/user/mirante.service
systemctl --user daemon-reload
systemctl --user enable --now mirante.service
tailscale serve --bg --https=8123 http://127.0.0.1:8123
```

## Arquitetura

- `src/main.rs` — argumentos, estado, rotas (`axum`).
- `src/config.rs` — `mirante.toml` (TOML, `serde`).
- `src/probe.rs` — verificação periódica por TCP (sem dependência de cliente
  HTTP) e snapshot para `/api/status`.
- `src/term.rs` — PTY (`portable-pty`) ⇄ WebSocket. Protocolo em JSON para
  entrada (`{"t":"i","d":"..."}`) e redimensionamento (`{"t":"r","c":80,"r":24}`);
  saída vai em frames binários.
- `src/web.rs` — páginas (HTML embutido via `include_str!`), arquivos estáticos,
  Basic Auth e `/healthz`.
- `src/themes.rs` — lista de temas.
- `src/sysinfo.rs` — amostra CPU, memória, disco, carga e uptime (via `/proc` e
  `statvfs`), expostos em `/api/sys`.
- `src/icons.rs` — ícones pixel art 16×16 em SVG inline.
- `static/` — HTML, CSS (temas), JS e o xterm.js vendorizado.
