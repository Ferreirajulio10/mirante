use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::extract::{Query, State};
use axum::response::IntoResponse;
use futures_util::{SinkExt, StreamExt};
use portable_pty::{native_pty_system, CommandBuilder, PtySize};
use serde::Deserialize;
use std::io::{Read, Write};
use tokio::sync::mpsc;

use crate::AppState;

#[derive(Deserialize)]
pub struct TermParams {
    pub cols: Option<u16>,
    pub rows: Option<u16>,
}

pub async fn ws_handler(
    ws: WebSocketUpgrade,
    State(state): State<AppState>,
    Query(p): Query<TermParams>,
) -> impl IntoResponse {
    ws.on_upgrade(move |socket| handle(socket, state, p))
}

/// Protocolo (texto, JSON):
///   cliente -> servidor: {"t":"i","d":"texto digitado"} | {"t":"r","c":80,"r":24}
///   servidor -> cliente: frames binários com a saída crua do PTY
async fn handle(socket: WebSocket, state: AppState, p: TermParams) {
    let cols = p.cols.unwrap_or(80).clamp(20, 500);
    let rows = p.rows.unwrap_or(24).clamp(5, 200);

    let pair = match native_pty_system().openpty(PtySize {
        rows,
        cols,
        pixel_width: 0,
        pixel_height: 0,
    }) {
        Ok(pair) => pair,
        Err(e) => {
            let mut socket = socket;
            let _ = socket
                .send(Message::Text(format!("falha ao abrir pty: {e}\r\n").into()))
                .await;
            return;
        }
    };

    let cfg = state.cfg();
    let mut cmd = CommandBuilder::new(&cfg.terminal.shell);
    if std::path::Path::new(&cfg.terminal.shell)
        .file_name()
        .map(|n| n == "bash" || n == "zsh")
        .unwrap_or(false)
    {
        cmd.arg("-l");
    }
    if let Some(cwd) = &cfg.terminal.cwd {
        cmd.cwd(cwd);
    } else if let Ok(home) = std::env::var("HOME") {
        cmd.cwd(home);
    }
    cmd.env("TERM", "xterm-256color");
    cmd.env("COLORTERM", "truecolor");

    let mut child = match pair.slave.spawn_command(cmd) {
        Ok(c) => c,
        Err(e) => {
            let mut socket = socket;
            let _ = socket
                .send(Message::Text(
                    format!("falha ao iniciar shell: {e}\r\n").into(),
                ))
                .await;
            return;
        }
    };
    drop(pair.slave);

    let master = pair.master;
    let mut reader = match master.try_clone_reader() {
        Ok(r) => r,
        Err(e) => {
            let mut socket = socket;
            let _ = socket
                .send(Message::Text(
                    format!("falha ao anexar ao pty: {e}\r\n").into(),
                ))
                .await;
            let _ = child.kill();
            return;
        }
    };
    let mut writer = match master.take_writer() {
        Ok(w) => w,
        Err(e) => {
            let mut socket = socket;
            let _ = socket
                .send(Message::Text(
                    format!("falha ao anexar ao pty: {e}\r\n").into(),
                ))
                .await;
            let _ = child.kill();
            return;
        }
    };

    let (tx, mut rx) = mpsc::unbounded_channel::<Vec<u8>>();
    std::thread::spawn(move || {
        let mut buf = [0u8; 8192];
        loop {
            match reader.read(&mut buf) {
                Ok(0) => {
                    let _ = tx.send(Vec::new());
                    break;
                }
                Ok(n) => {
                    if tx.send(buf[..n].to_vec()).is_err() {
                        break;
                    }
                }
                Err(_) => break,
            }
        }
    });

    let (mut sink, mut stream) = socket.split();
    loop {
        tokio::select! {
            out = rx.recv() => match out {
                Some(v) if v.is_empty() => break,
                Some(v) => {
                    if sink.send(Message::Binary(v.into())).await.is_err() { break; }
                }
                None => break,
            },
            msg = stream.next() => match msg {
                Some(Ok(Message::Text(t))) => {
                    if let Ok(v) = serde_json::from_str::<serde_json::Value>(&t) {
                        match v.get("t").and_then(|x| x.as_str()) {
                            Some("i") => {
                                if let Some(d) = v.get("d").and_then(|x| x.as_str()) {
                                    let _ = writer.write_all(d.as_bytes());
                                    let _ = writer.flush();
                                }
                            }
                            Some("r") => {
                                let c = v.get("c").and_then(|x| x.as_u64()).unwrap_or(cols as u64) as u16;
                                let r = v.get("r").and_then(|x| x.as_u64()).unwrap_or(rows as u64) as u16;
                                let _ = master.resize(PtySize {
                                    rows: r.clamp(5, 200),
                                    cols: c.clamp(20, 500),
                                    pixel_width: 0,
                                    pixel_height: 0,
                                });
                            }
                            _ => {}
                        }
                    }
                }
                Some(Ok(Message::Binary(b))) => {
                    let _ = writer.write_all(&b);
                    let _ = writer.flush();
                }
                Some(Ok(Message::Close(_))) | None => break,
                _ => {}
            }
        }
    }

    let _ = child.kill();
    let _ = child.wait();
}
