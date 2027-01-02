#!/usr/bin/env bash
# Compila, instala o mirante de forma atômica (tmp + sync + mv), guarda um
# backup do binário para recuperação em caso de queda de energia, e reinicia.
set -euo pipefail
cd "$(dirname "$0")/.."

export CC="${CC:-$HOME/bin/zigcc}"
export CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_LINKER="${CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_LINKER:-$CC}"
"$HOME/.cargo/bin/cargo" build --release

BIN="$HOME/.local/bin/mirante"
BAK="$HOME/.local/share/mirante/mirante.good"
mkdir -p "$(dirname "$BIN")" "$(dirname "$BAK")"

cp -f target/release/mirante "$BIN.tmp"
sync
mv -f "$BIN.tmp" "$BIN"

cp -f "$BIN" "$BAK.tmp"
sync
mv -f "$BAK.tmp" "$BAK"
sync

systemctl --user restart mirante.service
sleep 1
systemctl --user is-active mirante.service
