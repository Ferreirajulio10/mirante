#!/usr/bin/env bash
# Teste de fumaça da API do mirante: sobe uma instância temporária (porta 8199
# e config própria em /tmp), exercita as rotas e o login por cookie, e derruba.
# Uso: scripts/smoke.sh [caminho-do-binario]
set -euo pipefail

DIR=$(mktemp -d)
PORT=8199
BASE="http://127.0.0.1:$PORT"
BIN="${1:-$(cd "$(dirname "$0")/.." && pwd)/target/release/mirante}"
PASS_OK=0

cat > "$DIR/mirante.toml" <<EOF
[server]
bind = "127.0.0.1:$PORT"
title = "smoke"
theme = "grafite"
probe_secs = 2

[terminal]
shell = "/bin/sh"

[[services]]
name = "Health"
url = "$BASE/healthz"
icon = "shield"
EOF

"$BIN" --config "$DIR/mirante.toml" >"$DIR/log" 2>&1 &
PID=$!
trap 'kill $PID 2>/dev/null || true; rm -rf "$DIR"' EXIT

for _ in $(seq 1 50); do
  curl -sf "$BASE/healthz" >/dev/null 2>&1 && break
  sleep 0.2
done

fail=0
chk() {
  if [ "$2" = "$3" ]; then echo "ok   $1"; else echo "FAIL $1 (esperado $2, veio $3)"; fail=1; fi
}
code() { curl -s -o /dev/null -w '%{http_code}' "$@"; }
jget() { python3 -c "import json,sys;d=json.load(sys.stdin);print($1)"; }

chk "healthz 200" 200 "$(code $BASE/healthz)"
chk "painel 200" 200 "$(code $BASE/)"
chk "terminal 200" 200 "$(code $BASE/terminal)"
chk "config 200" 200 "$(code $BASE/config)"
chk "login 200" 200 "$(code $BASE/login)"
chk "api/status lista com up" 1 "$(curl -s $BASE/api/status | jget "1 if isinstance(d,list) and 'up' in d[0] else 0")"
chk "api/sys com cpu_pct" 1 "$(curl -s $BASE/api/sys | jget '1 if "cpu_pct" in d else 0')"
chk "api/docker desligado" 0 "$(curl -s $BASE/api/docker | jget '1 if d.get("enabled") else 0')"
chk "api/config título" smoke "$(curl -s $BASE/api/config | jget 'd.get("title")')"

# login com senha local
PAYLOAD='{"auth":true,"user":"julio","password":"senha-smoke"}'
chk "salva login 200" 200 "$(code -X POST $BASE/api/config -H 'Content-Type: application/json' -d "$PAYLOAD")"
chk "senha gravada em hash" 1 "$(grep -c 'pbkdf2-sha256' "$DIR/mirante.toml")"
chk "painel sem cookie redireciona" 303 "$(code $BASE/)"
chk "api sem cookie 401" 401 "$(code $BASE/api/status)"
chk "login errado 401" 401 "$(code -X POST $BASE/api/login -H 'Content-Type: application/json' -d '{"user":"julio","password":"errada"}')"
chk "login certo 200" 200 "$(code -c "$DIR/jar" -X POST $BASE/api/login -H 'Content-Type: application/json' -d '{"user":"julio","password":"senha-smoke"}')"
chk "painel com cookie 200" 200 "$(code -b "$DIR/jar" $BASE/)"
chk "config com cookie 200" 200 "$(code -b "$DIR/jar" $BASE/config)"
chk "basic auth também aceita" 200 "$(code -u julio:senha-smoke $BASE/api/status)"
chk "basic auth errada 401" 401 "$(code -u julio:errada $BASE/api/status)"
chk "logout 200" 200 "$(code -b "$DIR/jar" -c "$DIR/jar" -X POST $BASE/api/logout)"
chk "depois do logout 303" 303 "$(code -b "$DIR/jar" $BASE/)"
chk "desliga login 200 (via basic auth)" 200 "$(code -u julio:senha-smoke -X POST $BASE/api/config -H 'Content-Type: application/json' -d '{"auth":false}')"
chk "aberto de novo 200" 200 "$(code $BASE/)"

if [ "$fail" = "0" ]; then PASS_OK=1; fi
echo
if [ "$PASS_OK" = "1" ]; then echo "SMOKE OK"; else echo "SMOKE FALHOU"; fi
exit $fail
