#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
cd "$SCRIPT_DIR"

BIN_PATH="$SCRIPT_DIR/target/release/rustbooth"
export RUSTBOOTH_DATA_DIR="${RUSTBOOTH_DATA_DIR:-$SCRIPT_DIR/data}"
export RUSTBOOTH_WEB_DIR="${RUSTBOOTH_WEB_DIR:-$SCRIPT_DIR/web}"
export HOST="${HOST:-0.0.0.0}"
export OPERATOR_PORT="${OPERATOR_PORT:-8080}"
export GALLERY_PORT="${GALLERY_PORT:-8081}"

GREEN='\033[0;32m'
CYAN='\033[0;36m'
YELLOW='\033[1;33m'
RED='\033[0;31m'
BOLD='\033[1m'
NC='\033[0m'

echo -e "${BOLD}${CYAN}[RUSTBOOTH] Pre-flight check...${NC}"

if ! command -v cargo >/dev/null 2>&1 || ! command -v rustc >/dev/null 2>&1; then
    echo -e "${RED}[ERROR] Rust toolchain (rustc / cargo) belum terinstal.${NC}"
    echo "Install dulu: curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh"
    exit 1
fi

NEED_COMPILE=0
if [ ! -x "$BIN_PATH" ]; then
    echo -e "${YELLOW}[CHECK] Binary release belum ada (fresh clone).${NC}"
    NEED_COMPILE=1
elif [ -n "$(find "$SCRIPT_DIR/src" "$SCRIPT_DIR/Cargo.toml" -newer "$BIN_PATH" 2>/dev/null)" ]; then
    echo -e "${YELLOW}[CHECK] Perubahan source code terdeteksi.${NC}"
    NEED_COMPILE=1
fi

if [ "$NEED_COMPILE" -eq 1 ]; then
    echo -e "${CYAN}[BUILD] Mengompilasi RustBooth (mode release)...${NC}"
    cargo build --release --manifest-path "$SCRIPT_DIR/Cargo.toml"
    echo -e "${GREEN}[BUILD] Kompilasi selesai.${NC}"
else
    echo -e "${GREEN}[CHECK] Binary release sudah up-to-date.${NC}"
fi

if ! "$BIN_PATH" check-init >/dev/null 2>&1; then
    echo ""
    echo -e "${YELLOW}[SETUP] Akun Admin belum dibuat.${NC}"
    read -r -p "Username Admin (contoh: admin): " init_user
    while true; do
        read -r -s -p "Password Admin (min 4 karakter): " init_pass
        echo ""
        if [ "${#init_pass}" -lt 4 ]; then
            echo -e "${YELLOW}[WARN] Password minimal 4 karakter.${NC}"
            continue
        fi
        read -r -s -p "Konfirmasi Password: " init_pass2
        echo ""
        if [ "$init_pass" != "$init_pass2" ]; then
            echo -e "${YELLOW}[WARN] Password tidak cocok.${NC}"
            continue
        fi
        break
    done
    "$BIN_PATH" set-admin "$init_user" "$init_pass"
fi

if command -v ss >/dev/null 2>&1; then
    if ss -tuln | grep -qE ":${OPERATOR_PORT}\b"; then
        echo -e "${RED}[ERROR] Port Operator ${OPERATOR_PORT} sudah dipakai.${NC}"
        exit 1
    fi
    if ss -tuln | grep -qE ":${GALLERY_PORT}\b"; then
        echo -e "${RED}[ERROR] Port Gallery ${GALLERY_PORT} sudah dipakai.${NC}"
        exit 1
    fi
fi

echo -e "${GREEN}[READY] Operator Capture : http://${HOST}:${OPERATOR_PORT}${NC}"
echo -e "${GREEN}[READY] Public Gallery   : http://${HOST}:${GALLERY_PORT}${NC}"
exec "$BIN_PATH"
