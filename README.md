# Seleksa

Aplikasi desktop latihan CPNS yang dibuat dengan Rust, Slint, dan SQLite. Data
disimpan secara lokal di direktori data aplikasi pada sistem operasi.

Aplikasi ini mendukung pengelolaan paket, impor JSON tervalidasi, simulasi
berwaktu, pengumpulan jawaban otomatis, penilaian TWK/TIU/TKP, pembahasan
jawaban, dan riwayat simulasi. Paket harus berisi 30 soal TWK, 35 soal TIU, dan
45 soal TKP agar simulasi dapat dimulai. Daftar paket dan riwayat simulasi dapat
digulir secara vertikal jika isinya bertambah. Saat simulasi berlangsung,
navigasi soal ditampilkan di sebelah kiri dalam kisi empat kolom yang dapat
digulir secara vertikal. Warna ubin menunjukkan soal yang belum dijawab, sudah
dijawab, ditandai untuk ditinjau, atau sudah dijawab sekaligus ditandai untuk
ditinjau; bingkai biru menandai soal yang sedang dibuka. Hasil simulasi
menampilkan satu soal pada satu waktu, dilengkapi navigasi soal empat kolom dan
tombol halaman sebelumnya/berikutnya. Memilih soal akan menampilkan jawaban
peserta, jawaban yang benar, dan pembahasannya. Tampilan simulasi menyembunyikan
navigasi paket dan riwayat agar peserta tetap fokus pada ujian. Antarmuka
mengikuti pola yang terinspirasi GNOME HIG: bilah judul kontekstual, kontrol
yang sederhana, jarak antarelemen yang konsisten, dan tindakan utama yang jelas.
Setiap entri riwayat memiliki tombol **Detail** untuk membuka tinjauan tiap soal,
termasuk jawaban peserta, jawaban yang benar, dan pembahasan.

## Menjalankan Aplikasi

```sh
cargo run --locked
```

Proses kompilasi Cargo dibatasi maksimal dua pekerjaan bersamaan melalui
`.cargo/config.toml`.

Aplikasi memeriksa rilis terbaru GitHub saat dijalankan. Jika ada versi yang
lebih baru daripada versi aplikasi saat ini, banner pembaruan akan muncul dan
tombol **Lihat rilis** membuka halaman rilis GitHub. Pemeriksaan memerlukan
koneksi internet; kegagalannya tidak menghalangi aplikasi untuk digunakan.

## AppImage Linux

Unduh AppImage x86_64 untuk Linux dari [rilis terbaru
Seleksa](https://github.com/pwaskito611/seleksa/releases/latest). Linux
adalah satu-satunya sistem operasi yang didukung secara langsung. Saat ini
belum ada paket native Windows atau macOS.

Untuk membuat AppImage x86_64 sendiri, pasang Rust dan `appimagetool`, lalu
jalankan perintah berikut dari direktori utama repositori:

```sh
./scripts/build-appimage.sh
```

File hasil kompilasi berada di `dist/Seleksa-x86_64.AppImage` dan diabaikan oleh
Git. Jadikan file tersebut dapat dieksekusi, lalu jalankan:

```sh
chmod +x dist/Seleksa-x86_64.AppImage
./dist/Seleksa-x86_64.AppImage
```

Jalankan pengujian lokal dengan perintah:

```sh
cargo test --locked
```

## Menjalankan AppImage dari Windows atau macOS

AppImage adalah aplikasi Linux, bukan file `.exe` Windows atau aplikasi `.app`
macOS, sehingga tidak dapat dijalankan langsung dengan mengekliknya di Windows
atau macOS. Jika hanya ingin menggunakan Seleksa, Anda tidak perlu membangun
aplikasi sendiri: jalankan AppImage yang sudah diunduh di lingkungan Linux
virtual.

### Windows

Untuk keseimbangan antara ringan dan mudah digunakan, gunakan
[MX Linux Xfce](https://mxlinux.org/download-links/) sebagai Linux di mesin
virtual. Distro ini menyediakan desktop Xfce yang lebih ringan daripada desktop
Linux yang lebih berat, tetapi tetap memiliki antarmuka desktop lengkap.

Pasang VirtualBox atau VMware, buat mesin virtual MX Linux **x86_64**, lalu
unduh AppImage Seleksa di dalam MX Linux. Alokasikan sekitar 2 CPU virtual,
RAM 4 GB, dan disk virtual 20 GB jika perangkat Anda mencukupi. Buka Terminal
di mesin virtual dan jalankan:

```sh
chmod +x ~/Downloads/Seleksa-x86_64.AppImage
~/Downloads/Seleksa-x86_64.AppImage
```

Sebagai alternatif yang lebih ringan, Windows 11 dengan WSLg dapat menjalankan
aplikasi Linux berantarmuka grafis. Pasang Debian melalui WSL, salin AppImage ke
lingkungan Linux, lalu jalankan perintah yang sama. AppImage mungkin memerlukan
dukungan FUSE; jika muncul masalah kompatibilitas, gunakan mesin virtual MX
Linux.

### macOS

Pada Mac Intel, buat mesin virtual MX Linux **x86_64** menggunakan UTM,
VirtualBox, atau VMware, lalu jalankan AppImage dengan perintah di atas. Pada
Mac dengan Apple silicon, AppImage x86_64 tidak berjalan langsung di mesin
virtual Linux ARM. Diperlukan emulasi mesin Linux x86_64 (misalnya melalui
UTM/QEMU), yang mungkin lebih lambat dan tidak dijamin kompatibel.

Mesin virtual hanya menyediakan lingkungan Linux untuk menjalankan AppImage;
cara ini tidak menghasilkan aplikasi native Windows atau macOS.

## Keterbatasan

Soal harus berbentuk teks; soal yang menggunakan gambar belum didukung. Batasan
ini menjaga aplikasi tetap sederhana untuk dibuat dan dipelihara. Pengembangan
dilakukan di tengah tanggung jawab lain, sehingga waktu untuk membuat dan
mendukung format soal yang lebih kompleks terbatas.

## Impor Soal JSON

Buat atau pilih paket, buka halaman **Detail**, lalu klik **Prompt JSON TWK**,
**Prompt JSON TIU**, atau **Prompt JSON TKP** untuk membuka dialog prompt.
Ikuti langkah berikut untuk mengimpor soal:

1. Salin prompt yang disediakan dengan mengeklik **Pilih Semua**, lalu tekan
   **Ctrl+C** (atau klik kanan dan pilih **Salin**).
2. Tempelkan prompt ke ChatGPT, DeepSeek, Claude, atau layanan AI chat lainnya
   yang memiliki akses penelusuran web. Prompt akan meminta riset dari sumber
   resmi terbaru serta jumlah soal yang masih dibutuhkan untuk kategori tersebut.
3. Salin hasil JSON dari AI mulai dari tanda `[` pertama sampai tanda `]`
   penutup. Jangan ikut menyalin teks pengantar atau penjelasan sebelum tanda
   `[`; hapus juga pagar Markdown seperti `` ```json `` jika ada.
4. Buat file dengan ekstensi `.json`, misalnya `soal-twk.json`, lalu tempelkan
   hasil JSON ke dalam file tersebut dan simpan.
5. Di halaman **Detail** paket, klik tombol **Import TWK JSON**,
   **Import TIU JSON**, atau **Import TKP JSON** sesuai kategori, lalu pilih
   file yang sudah dibuat.

Setiap file hanya boleh berisi soal untuk satu kategori.

File dapat berupa array langsung atau objek dengan properti `questions`.
Properti `category` pada soal bersifat opsional karena kategori sudah dipilih
melalui tombol impor.

Prompt meminta AI memastikan tanggal saat prompt dijalankan, mencari jadwal dan
kisi-kisi resmi seleksi CPNS terdekat, tidak mengarang jadwal jika belum ada
pengumuman resmi, mencantumkan referensi resmi dalam pembahasan, dan membuat
soal latihan orisinal. Prompt TIU melarang soal yang memerlukan gambar
sungguhan; diagram atau pola visual harus dilukiskan langsung dengan karakter
teks dan angka seperti `|`, `/`, `-`, `+`, `<`, dan `>`, bukan diganti label
seperti "Gambar 1" atau "Gambar 2". Opsi TKP diarahkan agar sama-sama masuk akal
dan serupa tingkat kelayakannya sehingga pilihan terbaik tidak mudah ditebak.
Prompt untuk semua kategori SKD juga menargetkan tingkat kesulitan dan beban
kognitif pengerjaan sekitar 50% lebih tinggi daripada soal latihan CPNS standar,
tanpa membuat soal ambigu, bertele-tele, atau di luar kisi-kisi.

```json
[
  {
    "prompt": "Apa dasar negara Indonesia?",
    "explanation": "Pancasila adalah dasar negara Indonesia.",
    "options": [
      { "label": "A", "text": "Pancasila", "is_correct": true },
      { "label": "B", "text": "UUD 1945", "is_correct": false }
    ]
  }
]
```

Format yang sama digunakan untuk TWK dan TIU. Masing-masing soal harus memiliki
tepat satu opsi yang benar. Untuk TKP, setiap opsi harus memiliki nilai
`tkp_score` unik dari 1 sampai 5, dan `is_correct` tidak boleh bernilai `true`.
Soal harus memiliki 1–5 opsi yang tidak kosong dengan label unik. Impor
menambahkan soal secara transaksional dan tidak boleh melampaui kuota 30 soal
TWK, 35 TIU, atau 45 TKP per paket. Paket boleh belum lengkap, tetapi simulasi
hanya dapat dimulai jika seluruh kuota terpenuhi.

## Lisensi

Proyek ini menggunakan Lisensi MIT. Lihat berkas [LICENSE](LICENSE).
