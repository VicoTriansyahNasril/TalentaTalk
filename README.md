# TalentaTalk v2

Platform latihan bahasa Inggris berbasis AI untuk para talenta. Fokusnya pada
**pengucapan** (fonem, kata, kalimat, ujian) dan **percakapan** (topik
profesional dan simulasi wawancara).

| Bagian | Teknologi | Folder |
|---|---|---|
| Aplikasi talenta | Flutter, BLoC, go_router | [`apps/mobile`](apps/mobile) |
| Dashboard admin | React 19, TypeScript, Vite, MUI | [`apps/admin`](apps/admin) |
| API utama | Rust, Axum, SQLx, PostgreSQL | [`services/api`](services/api) |
| Service AI (stateless) | Python 3.13, gRPC, Wav2vec2, faster-whisper, Gemini/Ollama | [`services/ai`](services/ai) |
| Kontrak | OpenAPI + Protobuf | [`contracts`](contracts) |

Desain lengkap: [`docs/superpowers/specs/2026-12-17-talentatalk-design.md`](docs/superpowers/specs/2026-12-17-talentatalk-design.md)

## Menjalankan lokal

Kebutuhan: Docker, Rust (stable), Python + [uv](https://docs.astral.sh/uv/),
Node 24, Flutter, [just](https://just.systems), dan `protoc`.

```bash
cp .env.example .env      # isi password lokal
just gen-jwt-key          # salin dua baris JWT_* ke .env
just up                   # postgres :55433, redis :56380, s3 :9200
(cd services/api && cargo run -- create-bucket)   # bucket rekaman di S3 lokal (sekali)
just seed-admin           # admin platform pertama dari PLATFORM_ADMIN_* (setelah API pernah jalan/migrasi)
just dev-ai               # gRPC :50051
just dev-api              # http://localhost:8200  (/health, /ready)
just dev-admin            # http://localhost:5174
just dev-mobile           # aplikasi Flutter
```

`just test` dan `just lint` menjalankan pemeriksaan untuk semua bagian.

Volume Postgres yang dibuat sebelum M1 belum punya role `talentatalk_app`; jalankan
`just db-roles` sekali (atau `docker compose -p talentatalk down -v` bila datanya boleh dibuang).

### Alur masuk

1. Admin platform masuk ke dashboard, membuat organisasi, lalu membuat admin organisasi.
2. Admin organisasi menambah talenta satu per satu atau mengimpor CSV/XLSX (unduh templatnya dulu).
3. Talenta masuk di aplikasi mobile dengan email dan kata sandi yang diberikan.

### Materi (M2)

- Admin platform mengelola materi **global** (terlihat oleh semua organisasi, hanya baca bagi
  mereka); admin organisasi mengelola materi organisasinya sendiri.
- Menu admin: Materi Pengucapan (fonem/kata/kalimat + IPA), Set Ujian (soal berurutan),
  Topik Percakapan (per level), dan Pertanyaan Wawancara (daftar berurutan). Masing-masing bisa
  diimpor dari CSV/XLSX dengan templat yang tersedia; satu baris salah = tidak ada yang disimpan.
- Urutan diubah dengan tombol naik/turun; bila daftar sudah berubah di tempat lain, muncul pesan
  "Urutan sudah berubah, muat ulang" dan daftar dimuat ulang.
- Aplikasi mobile membaca materi lewat `/v1/catalog/*` (hanya materi aktif, milik organisasi
  sendiri + global).

### Latihan pengucapan (M3)

1. Di aplikasi: **Latihan pengucapan** → tab Fonem/Kata/Kalimat → kategori → materi.
2. Tekan **Rekam**, ucapkan teksnya (maks. 15 detik), tekan **Berhenti**. Rekaman WAV 16 kHz mono
   diunggah ke `POST /v1/pronunciation/attempts` (validasi format/ukuran/durasi di API, maks. 20
   unggahan per menit per pengguna).
3. API menyimpan rekaman, membuat job di tabel `jobs`, dan *job runner* (di proses API) memanggil
   service AI lewat gRPC. Aplikasi melakukan polling `GET /v1/pronunciation/attempts/{id}` sampai
   muncul skor 0–100 dan status tiap fonem (benar / salah ucap / terlewat / tambahan).
4. Bila service AI mati, percobaan tetap antri (tidak menghabiskan jatah retry) dan gagal dengan
   pesan yang jelas setelah 30 menit.

Penilai default di service AI adalah **placeholder heuristik** (tanpa model, hasilnya ditandai
"Mode uji" di aplikasi). Cara mengaktifkan model Wav2Vec2 asli ada di
[`services/ai/README.md`](services/ai/README.md#mengaktifkan-model-asli-wav2vec2).

Variabel environment baru: API `JOB_RUNNER_ENABLED` (default `true`), `JOB_CONCURRENCY`
(default `4`); AI `SCORER_PROVIDER` (`heuristic`/`wav2vec2`), `WAV2VEC2_MODEL`, `WAV2VEC2_DEVICE`,
`HEURISTIC_SILENCE_RMS`.

### Pre-test & ujian (M4)

1. Setelah login pertama, aplikasi membuka **onboarding**: talenta bisa **Mulai pre-test** atau
   **Lewati dulu** (level awal `pemula`). Pre-test memakai set ujian berkategori `placement` /
   `pre-test` (milik organisasi lebih dulu, lalu global); tanpa set itu, onboarding tidak muncul
   dan beranda menampilkan "Pre-test belum tersedia".
2. Ujian dan pre-test berjalan per kalimat: tekan **Rekam**, bacakan, **Berhenti** → jawaban
   diunggah ke `POST /v1/exam-sessions/{id}/answers/{posisi}` dan dinilai oleh pipeline M3 di
   belakang layar; talenta langsung lanjut ke kalimat berikutnya (bisa rekam ulang).
3. **Selesai** (`POST …/finish`): kalimat yang dilewati bernilai 0, jawaban yang gagal dinilai
   tidak dihitung. Halaman hasil menunggu sampai semua jawaban dinilai, lalu menampilkan skor,
   level awal (pre-test: < 50 pemula, < 75 menengah, selain itu mahir), fonem yang paling sering
   salah, dan umpan balik per kalimat.
4. **Riwayat ujian** (`GET /v1/exam-sessions`) memuat semua ujian dan pre-test; status pre-test
   ada di `GET /v1/placement`. Rincian keputusan: `docs/superpowers/plans/2026-12-17-m4-pretest-exams.md`.

### Percakapan & wawancara (M5)

1. Kartu **Percakapan & Wawancara** di beranda membuka daftar topik (difilter sesuai level
   pre-test, bisa diganti "Semua") dan kartu **Simulasi wawancara**.
2. Talenta menjawab dengan mengetik atau **merekam** (maks. 60 detik, WAV). Giliran diunggah ke
   `POST /v1/conversations/{id}/turns`; job `conversation.reply` mentranskripsi rekaman, lalu
   balasan AI dialirkan kata demi kata lewat WebSocket `GET /v1/ws` (header `Authorization:
   Bearer …`). Tiap jawaban mendapat catatan tata bahasa dan, untuk rekaman, kecepatan bicara
   (kata/menit). Satu giliran menunggu balasan sebelumnya; maks. 20 giliran per sesi.
3. Wawancara memakai pertanyaan aktif milik organisasi (kalau kosong, pertanyaan global), maks. 5.
4. **Akhiri** → job `conversation.summary` membuat ringkasan: rata-rata WPM, catatan tata bahasa,
   kekuatan dan saran. Riwayat ada di `GET /v1/conversations`.
5. WebSocket yang sama mengirim hasil penilaian latihan (`attempt.updated`) dan ujian
   (`exam_session.completed`); aplikasi tetap melakukan polling cadangan bila koneksi putus.

Penyedia AI default adalah **placeholder deterministik** (`LLM_PROVIDER=fake`,
`SPEECH_PROVIDER=fake`): balasan, transkrip, dan umpan baliknya bukan hasil model sungguhan dan
ditandai **Mode uji** di aplikasi. Ollama/Gemini dan Whisper disambungkan setelah M7.

Variabel environment baru (service AI): `LLM_PROVIDER` (`fake`/`ollama`/`gemini`, default `fake`),
`FAKE_LLM_DELAY_MS` (default 40), `SPEECH_PROVIDER` (`fake`/`whisper`, default `fake`),
`WHISPER_MODEL`, `WHISPER_DEVICE`. Rincian keputusan:
`docs/superpowers/plans/2026-12-17-m5-conversation-interview.md`.

### Profil, riwayat & dashboard (M6)

1. **Profil** (ikon akun di beranda atau kartu *Profil & riwayat*): level awal, rata-rata skor
   latihan dan ujian, kecepatan bicara rata-rata, hari aktif 30 hari terakhir, hari beruntun, dan
   grafik aktivitas 14 hari (`GET /v1/me/progress`). **Riwayat** menggabungkan latihan, ujian,
   pre-test, percakapan, dan wawancara dalam satu daftar dengan filter (`GET /v1/me/history`).
2. **Dashboard admin organisasi**: jumlah talenta dan materi, talenta aktif 7 hari, grafik
   aktivitas 14 hari, aktivitas terbaru, paling aktif, dan skor tertinggi (minimal 3 latihan
   dalam 30 hari) — `GET /v1/analytics/overview`. Hanya talenta yang dihitung.
3. **Progres talenta** (klik nama di halaman Talenta): statistik, riwayat, hasil ujian/pre-test
   per kalimat dengan fonem lemah, serta transkrip dan ringkasan percakapan
   (`/v1/talents/{id}/progress|history|exam-sessions/{sid}|conversations/{sid}`). Admin hanya
   bisa **membaca** hasil talenta di organisasinya sendiri (kebijakan RLS baru); rekaman audio
   tetap tidak bisa dibuka admin.
4. **Set pre-test bawaan**: `cd services/api && cargo run -- seed-default-placement` membuat set
   global "Pre-test Bawaan" (10 kalimat) bila belum ada set pre-test global. Aman dijalankan
   berulang.

Rincian keputusan: `docs/superpowers/plans/2026-12-17-m6-profile-history-dashboard.md`.

Tampilan mobile aman untuk notch/Dynamic Island, home indicator, dan gesture bar; responsif dari
ponsel 320×568 hingga tablet 1024 px (dua kolom mulai 700 px), potret dan lanskap, ukuran teks
hingga 2×. Dashboard admin bisa dipakai dari lebar 360 px (navigasi lewat tombol menu, dialog
layar penuh, tabel bisa digeser ke samping).

### Pengerasan (M7)

1. **Rekaman di object storage**: rekaman latihan, ujian, dan percakapan disimpan di bucket
   S3-compatible (RustFS lokal) dengan kunci `audio/{pronunciation|conversation}/{org}/{user}/{id}.wav`;
   tabel `pronunciation_audio`/`conversation_audio` hanya menyimpan kunci, pemilik, dan RLS.
   Rekaman lama (sebelum M7) yang masih di Postgres tetap bisa diputar. Bucket harus privat.
2. **Impor/tambah talenta tanpa membocorkan email organisasi lain**: email yang sudah ada di
   organisasi sendiri dilaporkan per baris; email milik organisasi lain hanya menghasilkan pesan
   umum "Email tidak dapat dipakai" (impor: tanpa nomor baris), dan setiap konflik seperti itu
   dihitung — lebih dari 10 per jam per admin → 429.
3. **Job runner** menjaga semua slot (`JOB_CONCURRENCY`) tetap terisi (job lambat tidak menahan
   job lain), memperpanjang lease job yang masih berjalan, dan saat shutdown menunggu job yang
   sedang berjalan (maks. 30 detik).
4. **Retensi** (tiap jam di proses yang menjalankan runner, atau sekali lewat
   `cargo run -- purge-expired`): job `done` > 7 hari, job `failed`/`dead` > 30 hari, dan
   rekaman > 90 hari yang sudah selesai dinilai/dibalas dihapus beserta objeknya. Skor,
   transkrip, dan riwayat tetap ada.
5. **Observabilitas**: `GET /metrics` (format Prometheus: jumlah job per jenis/status, umur job
   antri tertua) hanya aktif bila `METRICS_TOKEN` diisi dan dipanggil dengan
   `Authorization: Bearer <token>`. `/ready` juga memeriksa object storage.
6. **Load test**: `LOADTEST_ADMIN_PASSWORD=… just loadtest admin@org.test --talents 10
   --concurrency 20 --duration 30` (jalankan ke database sementara; membuat talenta uji).
7. **Keamanan**: header `X-Content-Type-Options`, `X-Frame-Options`, `Referrer-Policy`, dan
   `Cache-Control: no-store` di semua respons; konfigurasi tidak pernah mencetak password/kunci;
   rate limit memakai satu koneksi Redis bersama (tidak lagi lolos saat beban tinggi); audit
   dependensi Rust (`cargo audit`) dan admin (`npm audit`) di CI.

Variabel environment baru (API, semua punya default aman; belum ada di `.env.example`):
`STORAGE_PROVIDER` (`s3` default / `memory`), `S3_ENDPOINT` (default `http://localhost:9200`),
`S3_REGION` (`us-east-1`), `S3_BUCKET` (`talentatalk-audio`), `S3_ACCESS_KEY`, `S3_SECRET_KEY`
(sama dengan kredensial RustFS di compose), `JOB_RETENTION_DAYS` (7),
`FAILED_JOB_RETENTION_DAYS` (30), `AUDIO_RETENTION_DAYS` (90; `0` = simpan selamanya),
`METRICS_TOKEN` (kosong = `/metrics` mati).

Rincian keputusan: `docs/superpowers/plans/2026-12-17-m7-hardening.md`.

## Status

- **M0 (fondasi)** selesai: kerangka keempat bagian, health check, kontrak awal, dan CI.
- **M1 (organisasi & akun)** selesai: login (JWT ES256 15 menit + refresh token berotasi),
  Row-Level Security per organisasi, manajemen organisasi untuk admin platform, manajemen dan
  impor talenta untuk admin organisasi, serta login/logout di aplikasi mobile.
- **M2 (materi)** selesai: materi pengucapan, set ujian, topik percakapan dan pertanyaan
  wawancara (CRUD, aktif/nonaktif, pengurutan atomik, impor massal dengan templat) di API dan
  dashboard admin, plus katalog baca-saja untuk talenta. Tes integrasi API dengan Postgres dan
  uji end-to-end lulus.
- **M3 (penilaian pengucapan)** selesai: unggah rekaman, antrian job di Postgres dengan runner
  (retry/backoff, lease), service AI `PhonemeScorer` dengan provider yang bisa diganti (heuristik
  default, Wav2Vec2 opsional), dan alur latihan fonem/kata/kalimat di aplikasi mobile (aman untuk
  notch/home indicator, responsif ponsel kecil hingga tablet). Tes integrasi API, pytest, tes
  Flutter, dan uji end-to-end (API + AI) lulus.
- **M4 (pre-test & ujian)** selesai: onboarding dengan pre-test penentu level awal, sesi ujian
  dari set ujian M2 (dinilai lewat pipeline M3), hasil dengan analisis fonem lemah dan riwayat,
  plus audit safe area/responsif seluruh layar mobile dan halaman admin. Tes integrasi API,
  tes Flutter dan Vitest, serta uji end-to-end (API + AI heuristik) lulus.
- **M5 (percakapan & wawancara)** selesai: sesi percakapan per topik dan simulasi wawancara
  (teks atau rekaman), balasan AI yang dialirkan lewat WebSocket, umpan balik tata bahasa dan WPM
  per giliran, ringkasan akhir sesi, serta hasil penilaian latihan/ujian secara realtime. Penyedia
  LLM dan STT masih placeholder (mode uji). Tes integrasi API, pytest, tes Flutter dan Vitest,
  serta uji end-to-end (API + AI placeholder + WebSocket) lulus.
- **M6 (profil, riwayat, dashboard)** selesai: statistik dan riwayat gabungan di profil mobile,
  dashboard analitik admin organisasi, halaman progres talenta (riwayat, hasil ujian, transkrip
  percakapan) dengan akses baca admin lewat RLS, serta perintah set pre-test bawaan. Tes
  integrasi API, tes Flutter dan Vitest, serta uji end-to-end lulus.
- **M7 (pengerasan)** selesai: rekaman pindah ke object storage S3-compatible, kebocoran email
  antar-organisasi ditutup, job runner berkelanjutan dengan perpanjangan lease dan shutdown yang
  rapi, retensi job dan rekaman, metrics Prometheus, skrip load test, serta perbaikan dari review
  keamanan. Tes integrasi API, pytest, tes Flutter dan Vitest, uji end-to-end (API + AI
  placeholder + RustFS) dan load test lokal lulus.

Semua tahap §8 selesai. Berikutnya: menyambungkan layanan asli (Wav2Vec2, Whisper, Gemini/Ollama,
S3 produksi) — lihat bagian *Out of scope (after M7)* di rencana M7.
