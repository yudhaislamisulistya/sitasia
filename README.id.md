<div align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="apps/web/public/brand/horizontal-dark.svg" />
    <source media="(prefers-color-scheme: light)" srcset="apps/web/public/brand/horizontal-light.svg" />
    <img alt="Sitasia" src="apps/web/public/brand/horizontal-light.svg" width="320" />
  </picture>

  <p><strong>Pengelola referensi dan sitasi open-source yang cepat dan offline-first</strong></p>

  <p><a href="README.md">English</a> · <strong>Bahasa Indonesia</strong></p>

  <p>
    <a href="https://github.com/yudhaislamisulistya/sitasia/releases/latest"><img alt="Rilis Terbaru" src="https://img.shields.io/github/v/release/yudhaislamisulistya/sitasia?label=release&color=0E5A5F" /></a>
    <a href="https://github.com/yudhaislamisulistya/sitasia/releases/latest"><img alt="Platform" src="https://img.shields.io/badge/platform-macOS%20%7C%20Windows%20%7C%20Linux%20%7C%20Docker-D94E28" /></a>
    <a href="LICENSE"><img alt="Lisensi: MIT" src="https://img.shields.io/badge/license-MIT-F2B705" /></a>
  </p>

  <p>
    <a href="#tur-fitur">Tur Fitur</a> ·
    <a href="#macos-apple-silicon--intel">macOS</a> ·
    <a href="#windows-10--11-x64">Windows</a> ·
    <a href="#linux-x86_64">Linux</a> ·
    <a href="#server-self-hosted-docker-compose">Docker</a> ·
    <a href="#plugin-menulis--browser-connector">Word / LibreOffice / Google Docs</a>
  </p>
</div>

![Perpustakaan Sitasia dalam Bahasa Indonesia dengan koleksi, tag, koleksi pintar, dan panel detail](docs/images/features/library-id.webp)

**Sitasia** adalah alternatif open-source untuk Mendeley dan Zotero. Referensi, PDF, highlight, dan catatan disimpan di komputer Anda sendiri. Sitasia tetap berjalan tanpa internet, dan bisa juga dipasang sebagai server self-hosted untuk lab atau kampus.

Sitasia dibangun dengan inti Rust (`sitasia-core`), aplikasi desktop Tauri v2 + SQLite FTS5, server Axum + PostgreSQL, frontend Svelte 5 bersama, plugin untuk Word, LibreOffice, dan Google Docs, serta browser connector Manifest V3.

## Daftar Isi

- [Tur Fitur](#tur-fitur)
  - [Menata perpustakaan](#menata-perpustakaan)
  - [Menambah dan mengimpor referensi](#menambah-dan-mengimpor-referensi)
  - [Membaca, menandai, dan mencatat](#membaca-menandai-dan-mencatat)
  - [Sitasi dalam gaya apa pun](#sitasi-dalam-gaya-apa-pun)
  - [Menemukan paper dan memetakan sitasi](#menemukan-paper-dan-memetakan-sitasi)
  - [Systematic literature review](#systematic-literature-review)
  - [Tema, bahasa, dan AI](#tema-bahasa-dan-ai)
- [Instalasi](#instalasi)
  - [Unduhan](#unduhan)
  - [macOS (Apple Silicon & Intel)](#macos-apple-silicon--intel)
  - [Windows (10 / 11 x64)](#windows-10--11-x64)
  - [Linux (x86_64)](#linux-x86_64)
  - [Server Self-Hosted (Docker Compose)](#server-self-hosted-docker-compose)
- [Plugin Menulis & Browser Connector](#plugin-menulis--browser-connector)
  - [Microsoft Word](#microsoft-word)
  - [LibreOffice Writer](#libreoffice-writer)
  - [Google Docs](#google-docs)
  - [Browser Connector (Chrome, Edge, Firefox)](#browser-connector-chrome-edge-firefox)
- [Asisten AI & Sinkronisasi Desktop](#asisten-ai--sinkronisasi-desktop)
- [Struktur Monorepo](#struktur-monorepo)
- [Build dari Source](#build-dari-source)
- [Pemeriksaan & Benchmark](#pemeriksaan--benchmark)
- [Panduan Lainnya](#panduan-lainnya)
- [Lisensi & Kredit Gambar](#lisensi--kredit-gambar)

---

## Tur Fitur

### Menata perpustakaan

- **Koleksi** bertingkat tanpa batas, **tag** berwarna yang nama dan warnanya bisa langsung diubah, favorit, serta status sudah/belum dibaca.
- **Koleksi pintar**: filter tersimpan yang memperbarui diri, lengkap dengan saran berdasarkan isi perpustakaan Anda.
- **Workspace pribadi dan grup** dengan pengalih cepat.
- **Deteksi duplikat** dengan **Merge All** sekali klik, pemeriksaan kelengkapan sitasi, dan **peringatan retraksi** dari Crossref dan OpenAlex.
- **Tempat sampah** dengan fitur pulihkan, hapus permanen, dan kosongkan.
- Daftar tervirtualisasi untuk 10.000+ referensi. Panel detail bisa disembunyikan saat Anda butuh ruang.

Tekan `Cmd/Ctrl + K` untuk menjalankan semua aksi dari keyboard:

![Command palette berisi daftar aksi dan referensi](docs/images/features/palette.webp)

### Menambah dan mengimpor referensi

Tempel **DOI**, **arXiv ID**, **ISBN**, atau **PMID**, lalu Sitasia mengisi metadatanya dari Crossref, arXiv, OpenLibrary, atau PubMed.

![Mencari paper berdasarkan DOI](docs/images/features/magic-wand.webp)

Pindah dari aplikasi lain? Impor **BibTeX, RIS, CSL-JSON, atau EndNote XML**. File besar (2.000+ entri) menampilkan progres beserta perkiraan sisa waktu. Importer memisahkan kunci ganda, membuat kunci yang hilang, dan memulihkan entri dengan kurung kurawal tidak seimbang atau bagian akhir yang terpotong.

![Dialog impor dan ekspor](docs/images/features/import-export.webp)

- **Seret PDF** ke daftar untuk mengekstrak teks serta mendeteksi DOI, metadata XMP, dan informasi halaman pertama.
- **Cari PDF open-access** melalui arXiv, OpenAlex, dan Unpaywall, termasuk situs OJS kampus (`*.ac.id`) yang rantai TLS-nya tidak lengkap.

### Membaca, menandai, dan mencatat

Buka beberapa PDF dalam tab. Beri highlight dengan lima warna, tempel sticky note, ambil potongan area halaman, lalu ekspor semuanya sebagai Markdown.

![Pembaca PDF dengan highlight berwarna, sticky note, dan daftar anotasi](docs/images/features/pdf-reader.webp)

Tab **Notebook** menyimpan catatan Markdown dan **KaTeX** di samping paper. Tulis `[[Page 4]]` untuk membuat tautan yang melompat ke halaman tersebut.

![Tab Notebook dengan persamaan dan tautan halaman](docs/images/features/notebook.webp)

### Sitasi dalam gaya apa pun

Pilih paper, lalu sitasi dalam teks dan daftar pustaka langsung tersedia.

![Pemformat sitasi dengan sitasi APA dan daftar pustaka](docs/images/features/cite.webp)

- **87 gaya bawaan**, termasuk APA 7th, IEEE, Vancouver, Chicago, Harvard, MLA, dua preset Indonesia (penulis-tahun dengan `dkk.`, dan numerik untuk jurnal SINTA), serta dua keluaran LaTeX. Anda juga bisa mengunggah file `.csl` sendiri.
- **Quick Copy** dengan `Cmd/Ctrl + Shift + C`.
- **LaTeX**: salin `\cite{}`, `\parencite{}`, atau `\textcite{}`, ekspor `.bib` dan `.tex`, atau biarkan aplikasi desktop memperbarui file `.bib` secara otomatis.
- **Obsidian / Logseq**: ekspor perpustakaan sebagai vault Markdown.

### Menemukan paper dan memetakan sitasi

Cari di **OpenAlex, Semantic Scholar, Crossref, dan arXiv** sekaligus, lalu tambahkan hasilnya ke perpustakaan. Hasil pencarian disimpan dalam cache lokal.

![Hasil pencarian paper dengan jumlah sitasi dan label open access](docs/images/features/discover.webp)

Buka **graf sitasi** sebuah paper untuk melihat apa yang dikutipnya, siapa yang mengutipnya, dan topik di sekitarnya. Warnai berdasarkan klaster, tahun, atau relasi, cari node, atau perluas dari paper lain.

![Jaringan sitasi interaktif di sekitar satu paper](docs/images/features/graph.webp)

**My Publications** mengimpor karya Anda sendiri dari **OpenAlex**, **ORCID**, atau ekspor `.bib` Google Scholar. ID penulis SINTA bisa disimpan di profil yang sama, tetapi paper tidak diimpor dari SINTA.

### Systematic literature review

**SLR Matrix** mencatat tahap screening, keputusan, skor kualitas, metode, dataset, metrik, dan gap untuk setiap paper. Tambahkan kolom sendiri, lalu ekspor ke CSV, LaTeX, atau Markdown.

![Matriks SLR dengan keputusan screening dan skor kualitas](docs/images/features/slr.webp)

Diagram alir **PRISMA 2020** dibuat dari keputusan Anda dan bisa diunduh sebagai SVG.

![Diagram alir PRISMA di atas matriks SLR](docs/images/features/prisma.webp)

### Tema, bahasa, dan AI

Pilih mode terang atau gelap, salah satu dari enam tema warna, dan antarmuka **Inggris atau Bahasa Indonesia**.

| Pengaturan | Mode gelap |
| :---: | :---: |
| ![Pengaturan umum dengan pilihan tema warna](docs/images/features/settings.webp) | ![Perpustakaan dalam mode gelap](docs/images/features/library-dark.webp) |

**Ask AI** menjawab pertanyaan tentang sebuah paper dan menyebutkan halaman yang dipakainya. Fitur ini opsional dan bisa berjalan sepenuhnya offline dengan Ollama. Lihat [Asisten AI](#asisten-ai).

Sitasia juga menampilkan status online/offline, dan **Check for Updates** memberi tahu saat ada rilis baru.

---

## Instalasi

### Unduhan

Ambil installer terbaru dari **[GitHub Releases](https://github.com/yudhaislamisulistya/sitasia/releases/latest)**. Panduan ini memakai v0.5.2. Untuk rilis yang lebih baru, ganti nomor versi pada nama file.

| Platform | Arsitektur | File | Keterangan |
| :--- | :--- | :--- | :--- |
| **macOS** | Apple Silicon (seri M) | `Sitasia_0.5.2_aarch64.dmg` | Perlu satu langkah tambahan saat pertama dibuka |
| **macOS** | Intel (x86_64) | `Sitasia_0.5.2_x64.dmg` | Perlu satu langkah tambahan saat pertama dibuka |
| **Windows** | Windows 10 / 11 (x64) | `Sitasia_0.5.2_x64-setup.exe` | **Direkomendasikan** |
| **Windows** | Windows 10 / 11 (x64) | `Sitasia_0.5.2_x64_en-US.msi` | MSI untuk pemasangan terkelola |
| **Linux** | Debian / Ubuntu (x86_64) | `Sitasia_0.5.2_amd64.deb` | Menambahkan entri menu |
| **Linux** | Distribusi lain (x86_64) | `Sitasia_0.5.2_amd64.AppImage` | Portabel |
| **Add-in Word** | Windows / macOS / Web | `sitasia-word-manifest.xml` | Opsional, tersedia juga di dalam aplikasi |
| **LibreOffice** | Semua platform | `sitasia-writer.oxt` | Opsional, tersedia juga di dalam aplikasi |

> [!NOTE]
> Installer desktop belum ditandatangani dengan Apple Developer ID atau sertifikat Microsoft Authenticode berbayar. Karena itu, macOS Gatekeeper dan Windows SmartScreen menampilkan peringatan saat pertama kali dibuka. Unduh hanya dari halaman rilis resmi, lalu ikuti langkah di bawah.

---

### macOS (Apple Silicon & Intel)

Membutuhkan macOS 11 atau yang lebih baru.

**1. Unduh `.dmg` yang sesuai.** Periksa menu Apple → **About This Mac** (Tentang Mac Ini):

- Chip Apple seri M: `Sitasia_0.5.2_aarch64.dmg`
- Prosesor Intel: `Sitasia_0.5.2_x64.dmg`

**2. Buka `.dmg`, lalu seret Sitasia ke folder Applications.** Keluarkan (eject) disk image setelah penyalinan selesai.

![Ilustrasi: seret Sitasia ke folder Applications](docs/images/install/macos-drag.id.webp)

**3. Izinkan aplikasi saat pertama dibuka.** Karena aplikasi belum dinotarisasi, macOS mengarantinanya. Anda mungkin melihat *"Sitasia is damaged and can't be opened"* atau *"Apple could not verify…"*, atau aplikasi langsung tertutup. Pakai **salah satu** cara berikut, cukup sekali per instalasi.

#### Opsi A: Terminal (tercepat)

Buka **Terminal** (`Cmd + Space`, ketik `Terminal`, tekan Enter), lalu jalankan:

```bash
xattr -cr /Applications/Sitasia.app
```

Jika perintah tidak menampilkan apa pun, artinya berhasil. Buka Sitasia dari Launchpad atau folder Applications.

![Ilustrasi: buka Terminal, jalankan perintah xattr, lalu buka Sitasia](docs/images/install/macos-terminal.id.webp)

Jika macOS masih memblokir aplikasi, atau aplikasi langsung tertutup, tandatangani ulang secara lokal lalu buka lagi:

```bash
codesign --force --deep --sign - /Applications/Sitasia.app
```

#### Opsi B: Pengaturan Sistem

1. Buka **Sitasia** dari **Applications**. Saat peringatan muncul, klik **Selesai** (Done). **Jangan** klik *Pindahkan ke Tong Sampah* (Move to Trash).
2. Buka **Pengaturan Sistem → Privasi & Keamanan** (System Settings → Privacy & Security), lalu gulir ke **Keamanan** (Security).
3. Di samping pesan tentang Sitasia, klik **Tetap Buka** (Open Anyway).
4. Konfirmasi dengan kata sandi atau Touch ID, lalu klik **Buka** (Open).

![Ilustrasi: klik Selesai, lalu Tetap Buka di Privasi dan Keamanan](docs/images/install/macos-open-anyway.id.webp)

#### Pemecahan masalah di macOS

- **Melihat penyebab aplikasi tidak terbuka:**
  ```bash
  /Applications/Sitasia.app/Contents/MacOS/sitasia-desktop
  ```
- **Data Anda** (database SQLite dan PDF): `~/Library/Application Support/org.sitasia.desktop`

---

### Windows (10 / 11 x64)

**1. Unduh dan jalankan `Sitasia_0.5.2_x64-setup.exe`.**

**2. Jika SmartScreen muncul**, klik **Info selengkapnya** (More info), lalu **Tetap jalankan** (Run anyway).

![Ilustrasi: klik Info selengkapnya, lalu Tetap jalankan](docs/images/install/windows-smartscreen.id.webp)

**3. Ikuti wizard instalasi.** Klik **Next**, pertahankan atau ubah foldernya, tunggu sampai selesai, lalu klik **Finish**. Biarkan **Run Sitasia** tercentang agar aplikasi langsung terbuka.

![Empat halaman wizard instalasi Sitasia](docs/images/install/windows-wizard.webp)

<sub>Diambil dari installer resmi v0.5.2 yang dijalankan dengan Wine. Bingkai jendelanya berbeda di Windows.</sub>

**4. Buka Sitasia** dari Start Menu atau pintasan desktop.

#### Pemecahan masalah di Windows

- **"Failed to install WebView2"**: Sitasia membutuhkan Microsoft Edge WebView2 Runtime. Windows 11 dan Windows 10 yang rutin diperbarui sudah menyertakannya. Jika belum ada, installer akan mengunduhnya. Sambungkan internet lalu jalankan installer lagi, atau pasang dulu *Evergreen Bootstrapper* dari halaman WebView2 Microsoft.
- **Data Anda** (database SQLite dan PDF): `%APPDATA%\org.sitasia.desktop`

---

### Linux (x86_64)

#### Opsi A: Debian / Ubuntu (`.deb`, direkomendasikan)

Buka terminal di folder unduhan, lalu jalankan:

```bash
sudo apt install ./Sitasia_0.5.2_amd64.deb
```

![Memasang paket .deb di terminal](docs/images/install/linux-deb.webp)

Baris terakhir `N: Download is performed unsandboxed` hanyalah pemberitahuan `apt` yang tidak berbahaya. Buka **Sitasia** dari menu aplikasi, atau jalankan `sitasia-desktop`:

![Sitasia berjalan di Linux](docs/images/install/linux-app.webp)

#### Opsi B: AppImage (distribusi lain)

```bash
chmod +x Sitasia_0.5.2_amd64.AppImage
./Sitasia_0.5.2_amd64.AppImage
```

Jika sistem Anda tidak memiliki FUSE, tambahkan `--appimage-extract-and-run`:

![Menjalankan AppImage tanpa FUSE](docs/images/install/linux-appimage.webp)

#### Pemecahan masalah di Linux

- **Error FUSE di Ubuntu**: pasang FUSE, atau pakai `--appimage-extract-and-run` seperti di atas.
  ```bash
  sudo apt install -y libfuse2t64   # Ubuntu 24.04; pakai libfuse2 di 22.04
  ```
- **Jendela kosong atau berkedip** di Wayland atau NVIDIA:
  ```bash
  WEBKIT_DISABLE_DMABUF_RENDERER=1 sitasia-desktop
  ```
- **Data Anda** (database SQLite dan PDF): `~/.local/share/org.sitasia.desktop`

---

### Server Self-Hosted (Docker Compose)

Jalankan aplikasi web dan API untuk diri sendiri, lab, atau kampus. Anda membutuhkan Docker dengan plugin Compose.

**1. Ambil kodenya dan buat konfigurasi:**

```bash
git clone https://github.com/yudhaislamisulistya/sitasia.git
cd sitasia
cp .env.example .env
```

**2. Edit `.env` dan isi rahasia yang kuat:**

| Variabel | Isi |
| :--- | :--- |
| `POSTGRES_PASSWORD` | Kata sandi unik dan kuat. Pakai nilai yang sama di `DATABASE_URL`. |
| `JWT_SECRET` | Minimal 32 byte acak, misalnya dari `openssl rand -base64 48`. |
| `ALLOW_REGISTRATION` | Ubah ke `false` setelah semua orang memiliki akun. |
| `CORS_ALLOWED_ORIGINS` | Kosongkan untuk same-origin saja, atau isi daftar origin dipisah koma. |
| `TRUST_PROXY_HEADERS` | Biarkan `false`. Ubah ke `true` hanya di belakang reverse proxy tepercaya yang menimpa `X-Forwarded-For`. |
| `SITASIA_PORT` | Port di host, default `8080`. Pakai `127.0.0.1:8080` agar hanya menerima koneksi lokal, misalnya di belakang reverse proxy. |

**3. Jalankan stack.** Pada kali pertama, image dibangun dulu dan memakan waktu beberapa menit.

```bash
docker compose up -d
```

![Docker Compose menjalankan PostgreSQL dan server Sitasia](docs/images/install/docker-up.webp)

**4. Buka `http://localhost:8080` dan buat akun Anda.** Health check tersedia di `GET /api/v1/health`.

<p align="center"><img alt="Form pembuatan akun di aplikasi web self-hosted" src="docs/images/install/docker-register.webp" width="520" /></p>

Image siap pakai untuk `linux/amd64` dan `linux/arm64` tersedia di `ghcr.io/yudhaislamisulistya/sitasia`.

#### Layanan opsional

- **Penyimpanan kompatibel S3 (MinIO)**: isi `STORAGE_BACKEND=s3` di `.env`, lalu jalankan:
  ```bash
  docker compose --profile s3 up -d
  ```
- **Ekstraksi header GROBID** (butuh memori tambahan): isi `GROBID_URL=http://grobid:8070` di `.env`, lalu jalankan:
  ```bash
  docker compose --profile grobid up -d
  ```

#### Backup & restore

Nama volume diawali nama project Compose, yaitu `sitasia` jika Anda meng-clone ke folder dengan nama itu.

```bash
# Backup PostgreSQL
docker compose exec -T postgres pg_dump -U sitasia sitasia > sitasia-backup.sql

# Backup volume PDF lokal
docker run --rm -v sitasia_sitasia_blobs:/data:ro -v "$PWD":/backup alpine \
  tar czf /backup/sitasia-blobs.tar.gz -C /data .

# Restore PostgreSQL
docker compose exec -T postgres psql -U sitasia -d sitasia < sitasia-backup.sql
```

---

## Plugin Menulis & Browser Connector

Buka **Settings → Plugins** di Sitasia untuk memasang atau mengunduh plugin. Aplikasi desktop (`http://127.0.0.1:23119`) dan server self-hosted sama-sama menyediakannya.

<p align="center"><img alt="Tab Plugins di aplikasi desktop setelah ekstensi LibreOffice terpasang" src="docs/images/plugins/desktop-plugins.webp" width="620" /></p>

Untuk menghubungkan plugin ke **server self-hosted**, buat dulu API key di aplikasi web melalui **Settings → API Keys**. Kuncinya diawali `sit_`.

<p align="center"><img alt="Membuat API key" src="docs/images/plugins/api-keys.webp" width="620" /></p>

### Microsoft Word

**1. Pasang add-in:**

- **macOS**: klik **1-Click Install Word Add-in**. Manifest disalin ke `~/Library/Containers/com.microsoft.Word/Data/Documents/wef/`. Mulai ulang Word, lalu buka **Insert → Add-ins → My Add-ins → Sitasia Cite**.
- **Windows**: unduh `manifest.xml` ke sebuah folder bersama (shared folder). Tambahkan folder itu di **Word → Options → Trust Center → Trust Center Settings → Trusted Add-in Catalogs**, centang **Show in Menu**, lalu mulai ulang Word.
- **Word di web**: pilih **Insert → Add-ins → Upload My Add-in**, lalu pilih manifest dari server HTTPS Anda.

**2. Hubungkan.** Klik **Connection** di panel *Sitasia Cite*. Pilih **Sitasia Desktop (Local Bridge)**, atau **Sitasia Self-Hosted Server** dengan URL dan API key Anda.

**3. Sitasi.** Cari, pilih satu atau beberapa paper, lalu klik **Insert Citation**. Akhiri dengan **Insert / Update Bibliography**.

![Panel Sitasia Cite: pengaturan koneksi di kiri, perpustakaan di kanan](docs/images/plugins/word-task-pane.webp)

<sub>Panel dibuka di browser dengan perpustakaan demo.</sub>

- Sitasi disisipkan sebagai kotak teal yang bisa diklik. Klik salah satunya untuk menemukan referensinya di panel.
- Label **Cited / Uncited** menunjukkan referensi yang sudah dipakai dokumen, dan **Update References** memperbarui semuanya di tempat.
- Data sitasi disimpan di dalam file `.docx`.
- Manifest yang sudah terpasang diperbarui otomatis saat Sitasia Desktop diperbarui.

Detail lebih lanjut: [`extensions/word-addin/README.md`](extensions/word-addin/README.md)

### LibreOffice Writer

**1. Pasang ekstensi.** Klik **1-Click Install to LibreOffice** di **Settings → Plugins**. Jika LibreOffice tidak terdeteksi, unduh `sitasia-writer.oxt` lalu tambahkan melalui **Tools → Extension Manager → Add…**.

**2. Mulai ulang Writer.** Menu **Sitasia** akan muncul. Biarkan Sitasia Desktop tetap berjalan selama Anda menulis.

![Menu Sitasia di LibreOffice Writer](docs/images/plugins/libreoffice-menu.webp)

**3. Pilih Insert Citation…**, cari berdasarkan judul, penulis, atau DOI, lalu pilih referensinya.

![Memilih referensi di LibreOffice Writer](docs/images/plugins/libreoffice-select.webp)

**4. Pilih Insert Bibliography** untuk menambahkan daftar pustaka. Ubah gayanya dengan **Set Citation Style…**.

![Sitasi dalam teks dan daftar pustaka di LibreOffice Writer](docs/images/plugins/libreoffice-result.webp)

Detail lebih lanjut: [`extensions/libreoffice-writer/README.md`](extensions/libreoffice-writer/README.md)

### Google Docs

Add-on Google Docs membutuhkan **server self-hosted** yang bisa diakses melalui HTTPS.

**1. Salin ketiga file** dari **Settings → Plugins → Google Docs Add-on**.

<p align="center"><img alt="Tab Plugins di aplikasi web dengan tombol salin Google Docs" src="docs/images/plugins/web-plugins.webp" width="620" /></p>

**2. Tambahkan ke dokumen Anda.** Di Google Docs, buka **Extensions → Apps Script**:

- Ganti isi `Code.gs`.
- Tambahkan file HTML bernama `Sidebar`, lalu tempel `Sidebar.html`.
- Di **Project Settings**, aktifkan *Show "appsscript.json" manifest file in editor*, lalu tempel `appsscript.json`.

**3. Simpan, muat ulang dokumen, lalu buka Sitasia → Open Sitasia Cite.** Isi URL server dan API key di **Server Settings**, lalu cari dan sisipkan sitasi.

![Sidebar Google Docs: pengaturan server di kiri, hasil pencarian di kanan](docs/images/plugins/google-docs-sidebar.webp)

<sub>Sidebar ditampilkan di luar Google Docs dengan perpustakaan demo.</sub>

Detail lebih lanjut: [`extensions/google-docs-addon/README.md`](extensions/google-docs-addon/README.md)

### Browser Connector (Chrome, Edge, Firefox)

Simpan paper yang sedang Anda buka dengan sekali klik. Connector membaca metadata dari halaman penerbit (Highwire, Dublin Core, JSON-LD) dan mendukung Google Scholar, IEEE Xplore, ScienceDirect, Springer, Nature, ACM DL, arXiv, PubMed, Garuda/SINTA, serta jurnal OJS.

**1. Build ekstensi** (butuh Node.js 20+ dan `pnpm`):

```bash
pnpm install
pnpm build:extension
```

**2. Muat ke browser:**

- **Chrome / Edge**: buka `chrome://extensions` atau `edge://extensions`, aktifkan **Developer mode**, klik **Load unpacked**, lalu pilih `extensions/browser-connector/dist/chrome`.
- **Firefox**: buka `about:debugging#/runtime/this-firefox`, klik **Load Temporary Add-on…**, lalu pilih `extensions/browser-connector/dist/firefox/manifest.json`. Firefox menghapusnya saat browser dimulai ulang.

![Sitasia Connector di halaman ekstensi Chrome](docs/images/plugins/connector-load.webp)

**3. Hubungkan.** Klik ikon Sitasia, buka **Settings**, lalu pilih **Desktop Bridge**, atau **Self-Hosted Server** dengan URL dan API key Anda.

**4. Buka sebuah paper, klik ikonnya, periksa detailnya, lalu klik Save to Sitasia.**

![Menyimpan artikel open-access dengan browser connector](docs/images/plugins/connector-popup.webp)

---

## Asisten AI & Sinkronisasi Desktop

### Asisten AI

Buka **Settings → AI Assistant** untuk mengaktifkan Ask AI, ringkasan terstruktur, ekstraksi kolom SLR, dan pencarian semantik.

![Pengaturan asisten AI dengan server Ollama lokal](docs/images/features/ai-settings.webp)

| Provider | Yang dibutuhkan |
| :--- | :--- |
| **Ollama (lokal)** | `http://127.0.0.1:11434`, model seperti `llama3.2` atau `qwen2.5`, dan `nomic-embed-text` untuk embedding. Berjalan offline. |
| **Kompatibel OpenAI** | Base URL, API key, dan nama model (OpenAI, Groq, OpenRouter, vLLM, dan lainnya). |
| **Google Gemini** | API key Gemini dan nama model. |
| **Custom** | Nama provider, base URL, path chat dan embeddings, serta header API key. |

### Otomasi & sinkronisasi desktop

Buka **Settings → Desktop & Sync** di aplikasi desktop:

<p align="center"><img alt="Pengaturan Desktop dan Sync" src="docs/images/install/desktop-sync.webp" width="620" /></p>

- **Watch Folder** mengimpor PDF baru dari sebuah folder, melewati duplikat berdasarkan SHA-256, dan menolak file di atas 100 MiB.
- **Auto-Export BibTeX** menjaga file `.bib` tetap mutakhir untuk LaTeX atau Overleaf.
- **Obsidian / Logseq Vault Export** menulis satu file Markdown per paper.
- **Self-Hosted Delta Sync** terhubung ke server Anda dengan URL dan API key `sit_...`. Setelah **Save sync config**, klik **Sync now**. Selanjutnya Sitasia melakukan sinkronisasi setiap 5 menit di latar belakang. PDF yang sudah ada di server (dicocokkan dengan SHA-256) tidak diunggah ulang.

> [!WARNING]
> **Keterbatasan yang diketahui di v0.5.2:** pada instalasi baru, **Sync now** bisa gagal dengan pesan `403 Forbidden: You do not have access to this workspace`. Perpustakaan desktop dan server memiliki ID workspace berbeda dan belum saling terhubung. Sampai ini diperbaiki, pindahkan referensi lewat **Import / Export**.

---

## Struktur Monorepo

```text
sitasia/
├── Cargo.toml                      # Root workspace Rust (MSRV 1.85)
├── pnpm-workspace.yaml             # Root workspace pnpm
├── Dockerfile                      # Container multi-stage Vite + Axum
├── docker-compose.yml              # Stack self-hosted (+ profil opsional s3 & grobid)
├── .env.example                    # Template environment variable server
├── .github/workflows/release.yml   # CI desktop lintas platform + Docker multi-arch
├── docs/
│   ├── images/                     # Screenshot dan ilustrasi untuk README
│   ├── MIGRATION.md                # Migrasi dari Mendeley & Zotero
│   └── SECURITY.md                 # Arsitektur keamanan & checklist audit
├── crates/
│   ├── sitasia-core/               # Model, parser, lookup, CSL, AI, plugin, PDF, dedup bersama
│   └── sitasia-sync/               # Protokol delta sync & resolusi konflik (LWW + merge)
├── apps/
│   ├── server/                     # Server Axum + migrasi PostgreSQL + BlobStore + hosting plugin
│   ├── desktop/                    # Aplikasi Tauri v2 + SQLite FTS5 + watcher + bridge + updater
│   └── web/                        # Frontend Svelte 5 bersama (Web & Desktop)
└── extensions/
    ├── browser-connector/          # Connector Manifest V3 untuk Chrome/Edge/Firefox
    ├── word-addin/                 # Add-in Microsoft Word (Office.js)
    ├── libreoffice-writer/         # Ekstensi LibreOffice Writer (.oxt)
    └── google-docs-addon/          # Add-on Apps Script Google Docs
```

---

## Build dari Source

### Prasyarat

- Rust `1.85+`, Node.js `20+`, dan `pnpm` (`corepack enable`).
- **Linux (Debian/Ubuntu)**:
  ```bash
  sudo apt-get install -y pkg-config libwebkit2gtk-4.1-dev libgtk-3-dev librsvg2-dev
  ```
- **macOS**: Xcode Command Line Tools (`xcode-select --install`).
- **Windows**: Visual Studio C++ Build Tools dan runtime WebView2.

### Menjalankan & membuat installer

```bash
pnpm install

# Jalankan aplikasi desktop dalam mode pengembangan
pnpm dev:desktop

# Build installer native (.AppImage/.deb, .dmg, atau .msi/.exe)
pnpm --filter @sitasia/desktop tauri build
```

Build rilis untuk Windows, macOS, Linux, dan image Docker multi-arch didefinisikan di [`.github/workflows/release.yml`](.github/workflows/release.yml).

### Local Bridge

Aplikasi desktop mendengarkan di `127.0.0.1:23119` untuk browser connector dan plugin menulis. Endpoint yang dilayani: `/word-addin/*`, `/plugins/sitasia-writer.oxt`, `/ping`, `/workspaces`, `/collections`, `/connector/save`, `/cite/search`, dan `/cite/format`.

---

## Pemeriksaan & Benchmark

Diukur di Linux x86_64 dengan 10.000 item (profil debug Rust, container PostgreSQL 16 Alpine, Node.js v20.19.2):

| Beban kerja | Metrik | Hasil | Target |
| :--- | :--- | :--- | :--- |
| Pencarian GIN PostgreSQL 16 (`apps/server`) | latensi rata-rata / p95 | **7.60 ms / 22.51 ms** | `< 50 ms` |
| Pencarian SQLite FTS5 (`apps/desktop`) | latensi rata-rata / p95 | **8.17 ms / 30.06 ms** | `< 50 ms` |
| Pengurutan (logika store `apps/web`) | `year` / `author` / `updated` / `title` | **1.06 / 2.72 / 3.40 / 7.70 ms** | `< 50 ms` |
| Daftar virtual (`@tanstack/virtual-core`, 100 frame) | baris dirender maks. / rata-rata frame | **27 baris / 0.025 ms** (maks. `0.277 ms`) | `<= 40 baris`, `< 16.6 ms` |

```bash
# Pemeriksaan & test workspace Rust
RUSTFLAGS="-D warnings" cargo check --workspace --all-targets
cargo test -p sitasia-core -p sitasia-sync
cargo test -p sitasia-desktop -- --nocapture
cargo test -p sitasia-server --test unit_tests

# Integrasi PostgreSQL & benchmark GIN 10k (isi TEST_DATABASE_URL)
TEST_DATABASE_URL=postgres://sitasia:sitasia@127.0.0.1:5432/sitasia \
  cargo test -p sitasia-server --test api_tests
TEST_DATABASE_URL=postgres://sitasia:sitasia@127.0.0.1:5432/sitasia \
  cargo test -p sitasia-server --test perf_tests -- --nocapture

# Pemeriksaan frontend, build, unit test & benchmark daftar virtual 10k / XSS
pnpm check:web && pnpm build:web && pnpm --filter @sitasia/web bench
node --test apps/web/tests/*.test.mjs

# Test plugin Office & browser connector
node --test extensions/word-addin/tests/plugin.test.mjs
pnpm check:extension && pnpm build:extension && pnpm test:extension

# Validasi Docker Compose
docker compose config --quiet
```

## Panduan Lainnya

- [Migrasi dari Mendeley & Zotero](docs/MIGRATION.md)
- [Arsitektur keamanan & checklist audit](docs/SECURITY.md)
- [Add-in Microsoft Word](extensions/word-addin/README.md)
- [Ekstensi LibreOffice Writer](extensions/libreoffice-writer/README.md)
- [Add-on Google Docs](extensions/google-docs-addon/README.md)

## Lisensi & Kredit Gambar

Sitasia dirilis di bawah [Lisensi MIT](LICENSE).

Screenshot menampilkan Sitasia v0.5.2 dengan data demo. Gambar bertanda *Ilustrasi* adalah gambar buatan, bukan screenshot. Dua screenshot memuat artikel open-access: Wilkinson dkk. (2016), [*The FAIR Guiding Principles*](https://doi.org/10.1038/sdata.2016.18), CC BY 4.0, dan Sandve dkk. (2013), [*Ten Simple Rules for Reproducible Computational Research*](https://doi.org/10.1371/journal.pcbi.1003285), CC BY. Semua merek dagang adalah milik pemiliknya masing-masing.
