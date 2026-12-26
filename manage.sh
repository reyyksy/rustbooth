#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
cd "$SCRIPT_DIR"

BIN_PATH="$SCRIPT_DIR/target/release/rustbooth"
export RUSTBOOTH_DATA_DIR="${RUSTBOOTH_DATA_DIR:-$SCRIPT_DIR/data}"
export RUSTBOOTH_WEB_DIR="${RUSTBOOTH_WEB_DIR:-$SCRIPT_DIR/web}"

if [ ! -x "$BIN_PATH" ]; then
    echo "[BUILD] Binary belum ada, mengompilasi dulu..."
    cargo build --release --manifest-path "$SCRIPT_DIR/Cargo.toml"
fi

if [ $# -ge 1 ]; then
    exec "$BIN_PATH" "$@"
fi

while true; do
    echo ""
    echo "=== RustBooth Manager ==="
    echo "1. Set / Reset Akun Admin"
    echo "2. Tambah Operator"
    echo "3. Lihat Daftar User"
    echo "4. Hapus User"
    echo "5. Buat Device Token"
    echo "6. Lihat Device Token"
    echo "7. Cabut (Revoke) Device Token"
    echo "8. Cek Statistik Storage"
    echo "9. Cleanup Sesi Kedaluwarsa"
    echo "0. Keluar"
    read -r -p "Pilih menu [0-9]: " choice
    case "$choice" in
        1)
            read -r -p "Username Admin: " u
            read -r -s -p "Password: " p; echo ""
            "$BIN_PATH" set-admin "$u" "$p"
            ;;
        2)
            read -r -p "Username Operator: " u
            read -r -s -p "Password: " p; echo ""
            "$BIN_PATH" add-operator "$u" "$p"
            ;;
        3) "$BIN_PATH" list-users ;;
        4)
            read -r -p "Username yang dihapus: " u
            "$BIN_PATH" delete-user "$u"
            ;;
        5)
            read -r -p "Label Device: " lbl
            "$BIN_PATH" create-device-token "$lbl"
            ;;
        6) "$BIN_PATH" list-tokens ;;
        7)
            read -r -p "ID Token yang dicabut: " tid
            "$BIN_PATH" revoke-token "$tid"
            ;;
        8) "$BIN_PATH" stats ;;
        9) "$BIN_PATH" cleanup ;;
        0) exit 0 ;;
        *) echo "Pilihan tidak valid." ;;
    esac
done
