# RustBooth

Aplikasi photobooth mandiri berbasis **Rust (Axum + Tokio + SQLite bundled)** dengan pemrosesan gambar lokal di browser (HTML5 Canvas & pure-JS GIF89a encoder), pemisahan dua port (**8080** untuk Operator/Capture dan **8081** untuk Galeri Publik), serta pembuatan **QR Code di sisi VPS**.

---

## Arsitektur Singkat

| Layanan | Port Default | Akses | Fungsi |
| :--- | :--- | :--- | :--- |
| Operator / Capture Studio | `8080` | Terproteksi (Login / Device Token) | Ambil foto, kelola template, kelola sesi, pengaturan & storage |
| Public Gallery | `8081` | Publik (tanpa login, token acak 12 char) | Lihat foto asli, hasil bingkai, GIF, unduh satuan/ZIP |

---

## Persyaratan

* **Linux / Debian / VPS** (rekomendasi: Debian 12/13 atau Instabox), **macOS**, atau **Windows**
* **Rust toolchain** (`rustc` & `cargo`)
* Compiler C (`gcc` / Xcode Command Line Tools / MSVC atau MinGW) — SQLite sudah `bundled`, tidak perlu `libsqlite3-dev`
* **Browser modern** (Firefox / Chrome / Edge) di perangkat penjepret

> **Catatan HTTPS untuk Kamera:** Browser modern memblokir `navigator.mediaDevices.getUserMedia()` pada `http://IP-VPS:8080` (kecuali `localhost`). Untuk penggunaan produksi lewat internet/IP publik, pasang reverse proxy HTTPS (misalnya Caddy atau Nginx + Let's Encrypt) di depan port `8080`.

---

## Cara Instalasi dari GitHub

### A. Linux / Debian / Ubuntu

#### 1. Install Rust & dependency dasar (jika belum ada)

```bash
sudo apt update && sudo apt install -y build-essential pkg-config git curl
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
source "$HOME/.cargo/env"
```

#### 2. Clone repository dari GitHub

```bash
git clone https://github.com/reyyksy/rustbooth.git rustbooth
cd rustbooth
```

#### 3. Beri izin eksekusi & jalankan

```bash
chmod +x run.sh manage.sh
./run.sh
```

---

### B. macOS

#### 1. Install Xcode Command Line Tools & Rust (jika belum ada)

```bash
xcode-select --install
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
source "$HOME/.cargo/env"
```

#### 2. Clone & jalankan

```bash
git clone https://github.com/reyyksy/rustbooth.git rustbooth
cd rustbooth
chmod +x run.sh manage.sh
./run.sh
```

---

### C. Windows (PowerShell / CMD)

#### 1. Install Rust & Git

1. Install **Git for Windows** dari [git-scm.com](https://git-scm.com/).
2. Install **Rust** lewat `rustup-init.exe` dari [rustup.rs](https://rustup.rs/).
   * Jika memakai toolchain default (`msvc`), pastikan **Visual Studio Build Tools** (komponen *Desktop development with C++*) terinstal agar tidak muncul error `linker link.exe not found`.
   * **Alternatif tanpa Visual Studio Build Tools (ringan):** gunakan toolchain GNU (`x86_64-pc-windows-gnu`):
     ```powershell
     rustup toolchain install stable-x86_64-pc-windows-gnu
     rustup default stable-x86_64-pc-windows-gnu
     ```

#### 2. Clone & compile

```powershell
git clone https://github.com/reyyksy/rustbooth.git rustbooth
cd rustbooth
cargo build --release
```

#### 3. Buat akun Admin pertama & jalankan server

```powershell
.\target\release\rustbooth.exe set-admin admin passwordku
.\target\release\rustbooth.exe
```

*(Opsional: jika ingin mengatur URL publik port `8081` di PowerShell sebelum menjalankan server:)*

```powershell
$env:RUSTBOOTH_PUBLIC_BASE_URL="http://<IP-LOKAL-PC>:8081"
.\target\release\rustbooth.exe
```

> **Catatan Firewall Windows:** Saat dijalankan pertama kali, izinkan akses jaringan untuk `rustbooth.exe` (atau buka port **8080** dan **8081** di Windows Defender Firewall) agar HP tamu di Wi-Fi yang sama bisa membuka galeri dari hasil scan QR.

---

Saat dijalankan pertama kali lewat `./run.sh` (Linux/macOS), skrip akan:
1. Mengecek ketersediaan `rustc` / `cargo`.
2. Mengompilasi binary release ke `target/release/rustbooth`.
3. Meminta username & password untuk akun **Admin** pertama.
4. Memeriksa apakah port `8080` dan `8081` kosong.
5. Menjalankan server Operator (`:8080`) dan Public Gallery (`:8081`).

---

## Konfigurasi Environment Variable (Opsional)

| Variable | Default | Keterangan |
| :--- | :--- | :--- |
| `HOST` | `0.0.0.0` | Alamat bind server |
| `OPERATOR_PORT` | `8080` | Port aplikasi Operator / Capture |
| `GALLERY_PORT` | `8081` | Port Galeri Publik client |
| `RUSTBOOTH_DATA_DIR` | `./data` | Lokasi database SQLite & file sesi/template |
| `RUSTBOOTH_WEB_DIR` | `./web` | Lokasi file statis frontend |
| `RUSTBOOTH_MAX_UPLOAD_MB` | `50` | Batas maksimum upload per request (MB) |
| `RUSTBOOTH_COOKIE_SECURE` | `false` | Set `true` jika sudah di belakang HTTPS |
| `RUSTBOOTH_PUBLIC_BASE_URL` | *(otomatis)* | Alamat publik port `8081` untuk URL QR Code |
| `RUSTBOOTH_ADMIN_USER` | *(kosong)* | Bootstrap admin non-interaktif |
| `RUSTBOOTH_ADMIN_PASS` | *(kosong)* | Password bootstrap admin non-interaktif |

Contoh menjalankan dengan URL publik kustom:

```bash
OPERATOR_PORT=8080 GALLERY_PORT=8081 \
RUSTBOOTH_PUBLIC_BASE_URL="http://IP-VPS:8081" \
./run.sh
```

---

## Manajemen Akun, Token & Storage (`./manage.sh`)

Jalankan menu interaktif:

```bash
./manage.sh
```

Atau langsung lewat argumen CLI:

```bash
./manage.sh set-admin admin passwordku
./manage.sh add-operator kasir1 pass1234
./manage.sh list-users
./manage.sh delete-user kasir1
./manage.sh create-device-token "Laptop Booth 1"
./manage.sh list-tokens
./manage.sh revoke-token <TOKEN_ID>
./manage.sh stats
./manage.sh cleanup        # hapus sesi yang sudah melewati masa retensi
./manage.sh cleanup 30     # hapus sesi lebih lama dari 30 hari
```

---

## Cara Pakai Singkat

1. Buka `http://localhost:8080` (atau URL VPS port `8080`) di browser.
2. Login menggunakan akun Admin / Operator yang dibuat saat setup.
3. Pilih template (bawaan tersedia 4: *Strip Klasik 3-Foto*, *Dual Strip 4R*, *Grid 4R*, *Polaroid Trio*).
4. Mulai sesi foto → kamera mengambil gambar lokal → browser merender strip/grid & GIF → file diunggah ke VPS → VPS membuat QR Code → hasil cetak siap di-print dengan QR Code sesi tersebut.
5. Client memindai QR Code dan langsung membuka galeri publik di port `8081` (`/p/<token>`), tanpa perlu login.

---

## Deployment di VPS Instabox

1. Buka port **`8080`** (Operator) dan **`8081`** (Public Gallery) melalui halaman/skrip `instabox.sh`.
2. Set `RUSTBOOTH_PUBLIC_BASE_URL` sesuai alamat publik port `8081` agar QR Code yang dihasilkan selalu mengarah ke URL yang benar.
3. Jalankan `./run.sh` (atau pasang sebagai service `systemd` agar otomatis menyala saat VPS reboot).

---

## Struktur Folder

```text
rustbooth/
├── Cargo.toml
├── run.sh          # Pre-flight check, auto-compile release, & start server
├── manage.sh       # CLI manajemen user, device token, statistik & cleanup
├── rancangan.md    # Dokumen rancangan arsitektur proyek
├── src/            # Backend Rust (Axum, Tokio, SQLite bundled, QR, Auth, Rate Limit)
└── web/
    ├── operator/   # UI Operator / Capture Studio (port 8080)
    └── gallery/    # UI Galeri Publik client (port 8081)
```

---

## Testing

Untuk menjalankan unit test Rust:

```bash
cargo test
```
