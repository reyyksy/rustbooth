# RustBooth — Project Context & Development Handoff

## 1. Tentang Proyek
RustBooth adalah proyek aplikasi photobooth mandiri berbasis Rust yang nantinya digunakan untuk menggantikan layanan photobooth berlangganan.
Aplikasi dirancang berbasis web. Program utama disimpan dan dijalankan di VPS, sedangkan perangkat untuk mengambil foto cukup menggunakan browser.
Pemrosesan foto, pengaturan layout, dan pemasangan bingkai dilakukan secara lokal melalui browser agar VPS tidak terbebani proses pengolahan gambar.
VPS berfungsi sebagai pusat aplikasi, konfigurasi, database, penyimpanan foto, pembuatan QR Code, dan penyedia galeri online.
Proyek ini masih berada pada tahap perancangan. Belum ada implementasi yang harus dianggap final.

## 2. Masalah yang Ingin Diselesaikan
Beberapa kebutuhan utama:
- Tidak ingin terus berlangganan aplikasi photobooth pihak ketiga.
- Ingin memiliki aplikasi sendiri yang dapat dikembangkan sesuai kebutuhan.
- Tidak ingin VPS terbebani proses rendering dan pengolahan foto.
- Tidak ingin memasang aplikasi khusus pada perangkat penjepret.
- Ingin hasil cetak memiliki QR Code yang mengarah ke galeri foto online.
- Ingin setiap sesi foto mempunyai link galeri sendiri.
- Ingin template dapat dibuat, diedit, disimpan, dan digunakan kembali.
- Ingin sistem dapat berjalan melalui satu perintah saat sudah selesai dikembangkan.
- Ingin seluruh aplikasi menggunakan ekosistem Rust sebisa mungkin, dengan frontend web menggunakan teknologi yang sesuai.

## 3. Kondisi Development Saat Ini
Perangkat development utama:
- Laptop ASUS VivoBook M3400QA.
- OS Debian 13.
- Desktop environment GNOME.
- Browser Firefox tersedia.
- Laptop digunakan sebagai lingkungan development awal.
- VPS menggunakan layanan Instabox dengan sistem Debian.

Kondisi VPS:
- Sudah pernah digunakan untuk menjalankan proyek pribadi.
- VPS dapat diakses dari internet.
- Tidak harus menggunakan tunnel.
- Port publik dapat dibuka melalui halaman/script instabox.sh.
- Pengguna dapat menentukan port yang ingin dipublikasikan.
- Pengalaman sebelumnya menunjukkan layanan dapat dijalankan melalui port yang dibuka tersebut.

Catatan: Jangan mengasumsikan VPS harus menggunakan Cloudflare Tunnel, localhost.run, atau layanan tunneling lain.

## 4. Arsitektur yang Diinginkan
Model utama: Centralized Application + Local Browser Processing.

### A. VPS — Central Server
Seluruh program utama disimpan dan dijalankan di VPS.
Tanggung jawab VPS:
1. Menyediakan website aplikasi photobooth.
2. Menyediakan API untuk perangkat penjepret.
3. Mengelola akun operator dan autentikasi perangkat.
4. Mengelola template photobooth.
5. Menyimpan konfigurasi template.
6. Mengelola data sesi foto.
7. Menerima upload foto asli.
8. Menerima hasil rendering lokal.
9. Menyimpan hasil akhir foto.
10. Menyimpan file GIF apabila tersedia.
11. Menghasilkan URL galeri setiap sesi.
12. Menghasilkan QR Code berdasarkan URL galeri.
13. Mengirim QR Code kembali ke browser perangkat penjepret.
14. Menyediakan galeri publik untuk client.

### B. Browser — Capture Device
Perangkat penjepret tidak perlu menginstal program photobooth khusus.
Operator cukup membuka website VPS melalui browser.
Tanggung jawab browser:
1. Menampilkan interface photobooth.
2. Mengakses kamera melalui browser API.
3. Menampilkan live preview.
4. Menjalankan countdown.
5. Mengambil foto.
6. Mengolah foto secara lokal.
7. Mengatur layout sesuai template.
8. Memasang bingkai.
9. Menghasilkan foto final.
10. Menghasilkan GIF jika fitur tersebut tersedia.
11. Mengirim foto dan hasil rendering ke VPS.
12. Menerima QR Code dari VPS.
13. Menampilkan preview hasil akhir.
14. Menjalankan proses printing melalui fasilitas browser/OS.

Pemrosesan lokal yang dimaksud adalah pemrosesan melalui JavaScript dan Canvas API di browser, bukan menjalankan aplikasi Rust terpisah di laptop.
Rust tetap menjadi teknologi backend utama.

### C. Public Gallery — Client
Client tidak harus memiliki akun.
Client hanya perlu melakukan scan QR Code pada hasil cetakan.
Fitur galeri:
- Melihat seluruh foto sesi.
- Melihat foto asli.
- Melihat hasil foto yang sudah diberi bingkai.
- Melihat GIF jika tersedia.
- Download foto.
- Download hasil lainnya yang disediakan.
- Membagikan link galeri.

Galeri dapat diakses tanpa autentikasi.

## 5. Alur Kerja yang Diinginkan
Urutan satu sesi photobooth:
1. Operator membuka website RustBooth di browser.
2. Operator melakukan autentikasi.
3. Browser meminta konfigurasi dari VPS.
4. Browser mengambil template yang tersedia di VPS.
5. Operator memilih template dan pengaturan sesi.
6. Client memulai sesi foto.
7. Browser mengakses kamera dan menampilkan live preview.
8. Client melakukan pengambilan foto.
9. Browser melakukan pemrosesan foto secara lokal.
10. Browser menyusun foto berdasarkan template yang dipilih.
11. Browser menghasilkan foto asli, hasil bingkai, dan GIF apabila tersedia.
12. Seluruh file yang diperlukan dikirim ke VPS.
13. VPS menyimpan seluruh file tersebut.
14. VPS membuat ID sesi dan URL galeri unik.
15. VPS menghasilkan QR Code berdasarkan URL galeri.
16. VPS mengirim QR Code kembali ke browser perangkat penjepret.
17. Browser menampilkan preview hasil foto dan QR Code.
18. Operator melakukan printing.
19. Client melakukan scan QR Code.
20. Client dapat mengakses seluruh hasil foto melalui galeri publik.

Catatan penting:
QR Code harus dihasilkan oleh VPS, bukan browser, karena URL galeri dan identitas sesi dikelola oleh VPS.

## 6. Sistem Template
Template harus tersimpan secara terpusat di VPS.
Operator dapat membuat template sendiri, bukan hanya menggunakan template bawaan.

Dua kelompok pengaturan yang diinginkan:
### Photo Template
- Ukuran kanvas.
- Jumlah foto.
- Posisi foto.
- Ukuran foto.
- Crop.
- Bingkai.
- Warna latar.
- Font.
- Teks.
- Logo.
- Dekorasi.
- Layout photostrip.
- Pengaturan ekspor.

### QR dan Print Layout
- Posisi QR Code.
- Ukuran QR Code.
- Posisi teks.
- Logo.
- Informasi tambahan.
- Ukuran kertas.
- Layout hasil cetak.

Template disimpan sebagai konfigurasi dan aset, misalnya JSON, SVG, PNG, dan font.
Browser mengambil template dari VPS dan melakukan rendering secara lokal.
Perubahan template disimpan kembali ke VPS sehingga dapat digunakan pada sesi berikutnya.
Template harus bisa digunakan kembali tanpa harus melakukan perubahan source code atau compile ulang backend.

## 7. Pembagian Port dan Akses
Pengguna ingin layanan dipisahkan berdasarkan fungsi.
Rancangan awal:

| Layanan | Contoh Port | Akses |
| :--- | :--- | :--- |
| Capture / Operator | 8080 | Terproteksi |
| Public Gallery | 8081 | Publik |

Angka port hanya contoh dan belum final.
Port publik dibuka melalui mekanisme instabox.sh milik Instabox.
Tidak perlu membuat port berbeda untuk setiap client.
Setiap client memiliki URL galeri berbeda, tetapi seluruh galeri dilayani melalui layanan dan port publik yang sama.
Contoh:
- http://IP-VPS:8081/p/a81f2
- http://IP-VPS:8081/p/b92d3
- http://IP-VPS:8081/p/c73e4

URL tersebut hanya contoh struktur.
Capture interface harus menggunakan autentikasi operator atau device token.
Public gallery tidak memerlukan autentikasi.

## 8. Teknologi yang Direncanakan
| Komponen | Teknologi |
| :--- | :--- |
| Backend | Rust |
| HTTP Framework | Axum |
| Async Runtime | Tokio |
| Frontend | HTML, CSS, JavaScript |
| Realtime | WebSocket |
| Camera | MediaDevices / WebRTC |
| Image Processing | Canvas API |
| GIF Processing | JavaScript GIF Encoder |
| Database lokal development | SQLite |
| Database production | PostgreSQL |
| QR Generator | Rust qrcode crate |
| Template | JSON + SVG + PNG |
| Storage | Filesystem VPS |
| Deployment | Linux + systemd |

Teknologi masih dapat disesuaikan apabila ditemukan solusi yang lebih cocok.
Jangan memaksakan seluruh bagian harus ditulis menggunakan Rust apabila browser API atau JavaScript lebih sesuai.

## 9. Kondisi Teknis dan Hal yang Belum Terselesaikan
Beberapa hal masih perlu diteliti dan dirancang:
1. Dukungan webcam melalui browser.
2. Dukungan DSLR dan mirrorless melalui browser. Tidak semua kamera menyediakan kontrol tethering melalui Web API.
3. Sistem rendering lokal yang efisien.
4. Pengolahan dan ekspor GIF.
5. Sistem printing dan pengaturan ukuran kertas.
6. Sistem upload file berukuran besar.
7. Pengelolaan template dan versi template.
8. Sistem retry apabila upload gagal.
9. Keamanan API operator.
10. Keamanan URL galeri publik.
11. Kebutuhan HTTPS agar MediaDevices dapat digunakan pada domain VPS.
12. Pengelolaan storage dan penghapusan sesi.

Hal-hal tersebut belum boleh dianggap sudah selesai atau memiliki implementasi final.

## 10. Perilaku Saat Internet Terputus
Target yang diinginkan:
- Kamera tetap dapat digunakan.
- Pengambilan foto tetap berjalan.
- Rendering tetap dilakukan lokal.
- File hasil foto disimpan sementara di browser/perangkat jika diperlukan.
- Upload dapat diulang ketika koneksi tersedia.

Namun QR Code dan galeri publik membutuhkan VPS.
Karena itu, jika internet terputus sebelum proses pembuatan QR selesai, sesi harus disimpan dan dapat dilanjutkan setelah koneksi pulih.

## 11. Target Akhir
Aplikasi final diharapkan memiliki karakteristik berikut:
- Program utama berada di VPS Instabox.
- Tidak perlu menginstal aplikasi photobooth khusus pada perangkat penjepret.
- Pengoperasian melalui browser.
- Pemrosesan gambar dilakukan lokal di browser.
- QR Code dibuat oleh VPS.
- Foto asli, GIF, dan hasil rendering disimpan di VPS.
- Template dibuat dan dikelola melalui aplikasi.
- Client dapat mengakses galeri tanpa login.
- Perangkat penjepret wajib memiliki autentikasi.
- Port capture dan public gallery dipisahkan.
- Setiap sesi menghasilkan URL galeri sendiri.
- Hasil cetak memuat QR Code yang sesuai dengan sesi.
- Aplikasi dapat dijalankan dengan satu perintah.
- Deployment dari laptop development ke VPS dapat dilakukan tanpa mengubah arsitektur aplikasi.

## 12. Arahan untuk AI yang Melanjutkan Proyek
AI yang menerima dokumen ini harus:
1. Memahami keseluruhan arsitektur sebelum memberikan implementasi.
2. Tidak mengubah konsep utama menjadi aplikasi desktop yang wajib diinstal di laptop.
3. Tidak menganggap seluruh image processing harus dilakukan di VPS.
4. Tidak membuat QR Code secara lokal karena QR harus berdasarkan URL yang dikelola VPS.
5. Tidak menyarankan tunnel sebagai solusi wajib karena VPS Instabox sudah mendukung pembukaan port publik melalui instabox.sh.
6. Tidak langsung membuat seluruh source code sebelum rancangan teknis disepakati.
7. Memisahkan fitur yang sudah diputuskan, yang masih berupa rencana, dan yang masih perlu diuji.
8. Mengutamakan solusi yang sederhana, modular, hemat resource, dan mudah dikembangkan.
9. Memberikan instruksi terminal yang konkret ketika masuk tahap implementasi.
10. Tidak mengasumsikan bahwa fitur kamera DSLR, printing, dan offline mode sudah pasti dapat berjalan hanya dengan browser.

Status proyek: PERANCANGAN ARSITEKTUR — BELUM MASUK IMPLEMENTASI.
Prioritas berikutnya adalah menyelesaikan spesifikasi teknis, alur komunikasi browser-VPS, sistem template, dan mekanisme penyimpanan sebelum memulai coding.
