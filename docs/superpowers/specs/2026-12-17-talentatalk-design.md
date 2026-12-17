# TalentaTalk v2 — Dokumen Desain

Tanggal: 2026-12-17 · Status: disetujui untuk mulai dibangun (fondasi)

## 1. Maksud dan alasan

TalentaTalk adalah platform latihan bahasa Inggris berbasis AI untuk para
"talenta", dengan fokus pada **pengucapan** (fonem, kata, kalimat, ujian) dan
**percakapan** (topik profesional dan simulasi wawancara). Versi 1 berupa
Flutter + React + FastAPI. Di dalamnya, penilaian fonem memakai Wav2vec2
(`bookbot/wav2vec2-ljspeech-gruut`) dengan gruut untuk G2P, transkripsi memakai
Whisper, dan LLM memakai Ollama/Gemini.

Platform ini dibangun ulang karena:

- harus melayani banyak pengguna serentak, dengan latensi yang tetap stabil;
- seluruh logika v1 (API, data, dan inferensi AI) berada dalam satu proses
  Python, sehingga satu inferensi berat ikut memperlambat semua request;
- repo v1 menyimpan `.env` di GitHub, dan keamanan secara umum perlu
  diperkuat;
- teknologi dipilih ulang ke versi stabil terbaru.

Proyek ini juga menjadi portofolio pemiliknya.

## 2. Tujuan, non-tujuan, anti-tujuan

**Tujuan**
- Paritas fitur dengan v1 (lihat §6), dengan arsitektur yang bisa diskalakan
  terpisah antara API dan AI.
- Penilaian pengucapan dengan umpan balik per fonem yang akurat dan cepat.
- Percakapan/wawancara yang terasa responsif (jawaban LLM di-stream).

**Non-tujuan (untuk v2 awal)**
- Migrasi data dari v1.
- Percakapan suara full-duplex real-time (v2 awal tetap berbasis giliran).
- Melatih (fine-tune) model sendiri.
- Deploy produksi dan load test skala penuh.

**Anti-tujuan**
- Service AI memegang data atau kredensial database.
- Lonjakan permintaan penilaian membuat API berhenti merespons.
- Kunci API atau rahasia apa pun masuk ke repo.

## 3. Batasan

- Mobile: Flutter (stabil terbaru, saat ini 3.47).
- Web admin: React + TypeScript.
- API utama: Rust. AI: Python.
- Satu monorepo, dan tiap service bisa di-deploy terpisah.
- Lokal dengan Docker Compose. LLM lokal (Ollama) untuk dev, Gemini API untuk
  staging/produksi.
- Commit tanpa trailer co-author/atribusi AI.

## 4. Pendekatan yang dipertimbangkan

| Pendekatan | Kelebihan | Kekurangan |
|---|---|---|
| A. Tetap satu backend Python (FastAPI) | Paling sederhana | Inferensi berat dan API berbagi proses; tidak sesuai target performa |
| **B. API Rust + service AI Python stateless (gRPC)** ✅ | API cepat dan stabil; AI diskalakan terpisah; AI tidak menyentuh database | Dua bahasa dan kontrak gRPC |
| C. Semua di Rust (candle/whisper-rs) | Satu bahasa | Ekosistem model dan G2P (gruut) jauh lebih matang di Python |

Dipilih **B** (keputusan pemilik). Berbeda dari rencana awal di percakapan,
penilaian asinkron tidak memakai antrian Redis yang dibaca Python. Antrian
dikelola oleh Rust (tabel job di Postgres), dan Python dipanggil lewat gRPC.
Dengan cara ini service AI tetap stateless dan bisa ditambah instansnya di
belakang load balancer tanpa akses database. *(Keputusan pembangun.)*

## 5. Arsitektur

```
Flutter (talenta) ──HTTPS/WS──┐
                              ├──► api (Rust, Axum) ──► PostgreSQL 18
React admin ─────HTTPS────────┘        │  │            Redis 8 (cache, rate limit, pub/sub)
                                        │  └──► object storage S3-compatible (audio)
                                        │
                                        └──gRPC──► ai (Python, stateless)
                                                    ├─ PhonemeScorer: Wav2vec2 (ONNX Runtime) + gruut + alignment
                                                    ├─ Transcriber: faster-whisper (CTranslate2)
                                                    └─ LLM: Gemini (google-genai) / Ollama (dev)
```

### 5.1 Komponen

| Folder | Teknologi | Tanggung jawab |
|---|---|---|
| `apps/mobile` | Flutter, flutter_bloc, go_router, dio, freezed, record (audio), flutter_secure_storage | Aplikasi talenta |
| `apps/admin` | React 19, TypeScript, Vite 8, MUI 9, TanStack Query, React Router, React Hook Form + Zod, openapi-fetch | Dashboard admin organisasi |
| `services/api` | Rust, Axum 0.8, Tokio, SQLx, tonic (client gRPC), utoipa, jsonwebtoken, argon2, calamine/rust_xlsxwriter, tracing | Semua REST/WS, data, job penilaian, impor Excel; **pemilik migrasi database** (`sqlx migrate`) |
| `services/ai` | Python 3.13 (uv), grpcio, onnxruntime, transformers (ekspor), gruut, faster-whisper, google-genai | Inferensi AI tanpa state |
| `contracts/` | `openapi.json` (dari utoipa) + `proto/ai/v1/*.proto` | Kontrak klien dan antar-service |
| `infra/` | Docker Compose | Postgres, Redis, object storage, Ollama (opsional) |

Python 3.13 dipilih alih-alih 3.14 karena dukungan wheel library ML-nya
(onnxruntime, ctranslate2, torch) paling luas. *(Keputusan pembangun; naikkan
setelah semua wheel tersedia.)*

### 5.2 Multi-tenancy (keputusan pembangun)

Talenta dan admin berada di bawah sebuah **organisasi**. Kolom
`organization_id` ditambahkan sejak awal karena menambahkannya belakangan jauh
lebih mahal, dan pola ini konsisten dengan EduTracer. Materi bisa global (milik
platform, `organization_id` null) atau milik organisasi. Isolasi data
ditegakkan di API (klaim `oid` di JWT) dan dengan Row-Level Security
PostgreSQL, sama seperti EduTracer. Peran: `platform_admin`, `org_admin`,
`talent`.

### 5.3 Autentikasi

- Argon2id untuk password.
- JWT akses 15 menit (ES256) dengan refresh token yang dirotasi dan disimpan
  sebagai hash di database.
- Mobile menyimpan token di secure storage. Admin web menyimpan refresh token
  di cookie httpOnly + SameSite=Strict dan access token di memori.
- Rate limit pada login dan endpoint AI per pengguna.

### 5.4 Alur penilaian pengucapan (asinkron)

1. Mobile merekam audio (WAV/Opus mono 16 kHz, maksimal sekitar 15 detik) lalu
   mengirimnya ke `POST /v1/pronunciation/attempts`.
2. API memvalidasi ukuran dan format, menyimpan audio ke object storage,
   membuat `pronunciation_attempts` (status `queued`) dan baris `jobs` dalam
   satu transaksi, lalu membalas `202` dengan id percobaan.
3. Job runner di API (task Tokio, konkurensi dibatasi semaphore, mengambil job
   dengan `FOR UPDATE SKIP LOCKED`) memanggil `ai.v1.Pronunciation/Score`
   dengan audio dan IPA target.
4. Service AI menjalankan Wav2vec2 CTC (ONNX) untuk mendapatkan fonem yang
   diucapkan, menyelaraskannya dengan fonem target (alignment berbasis edit
   distance), lalu mengembalikan skor total dan status setiap fonem
   (benar/salah/terlewat/tambahan).
5. API menyimpan hasil, mengubah status menjadi `done`, lalu mengirim event
   lewat WebSocket. Klien juga bisa melakukan polling `GET .../attempts/{id}`.

Retry dengan backoff dan timeout dijalankan per panggilan. Jika service AI
mati, permintaan tetap antri dan tidak gagal massal.

### 5.5 Alur percakapan/wawancara (sinkron, streaming)

Giliran pengguna: audio dikirim ke API, lalu API memanggil
`ai.v1.Speech/Transcribe` (faster-whisper) dan menghitung WPM. Setelah itu API
memanggil `ai.v1.Conversation/Reply` (server-streaming), dan token jawaban
diteruskan ke klien lewat WebSocket. Umpan balik grammar diminta ke LLM dalam
bentuk JSON terstruktur. Di akhir sesi, ringkasan (WPM rata-rata, isu grammar,
dan umpan balik wawancara) dibuat dan disimpan.

### 5.6 Provider LLM

Antarmuka `LlmProvider` di service AI memiliki dua implementasi: Gemini
(google-genai) dan Ollama. Provider dipilih lewat environment, dan prompt
diberi versi. Free tier Gemini dibatasi rate dan datanya dipakai Google, jadi
untuk produksi dibutuhkan tier berbayar.

## 6. Domain dan fitur

### 6.1 Model data inti (UUIDv7, timestamptz)

- `organizations`, `users`, `org_memberships` (peran), `refresh_tokens`
- `pronunciation_items` (org nullable, jenis `phoneme|word|sentence`, kategori
  fonem atau pasangan kontras, teks, IPA, arti, definisi, tingkat kesulitan)
- `exam_sets` (kategori, judul, aktif) dan `exam_items` (set, kalimat, IPA,
  urutan)
- `conversation_topics` (judul, deskripsi, level) dan `interview_questions`
  (org, pertanyaan, urutan, aktif, tag posisi)
- `pronunciation_attempts` (user, item, kunci audio, status, skor, perbandingan
  fonem jsonb, versi model, durasi)
- `placement_tests` (pre-test; skor baseline per user)
- `exam_sessions` dan `exam_answers` (mengacu ke attempts)
- `conversation_sessions` (jenis `conversation|interview`, topik, mulai/selesai,
  WPM, ringkasan jsonb) dan `conversation_turns` (peran, teks, kunci audio, WPM,
  isu grammar jsonb)
- `jobs` (antrian penilaian), `audit_logs`

### 6.2 Fitur (paritas v1)

**Talenta (mobile)**: onboarding dan pre-test; latihan fonem, kata, dan
kalimat (pasangan kontras); ujian pengucapan; percakapan topik profesional;
simulasi wawancara; profil dengan statistik (skor rata-rata, WPM, aktivitas);
riwayat semua sesi; serta login/logout dan penanganan sesi kedaluwarsa.

**Admin organisasi (web)**: dashboard analitik (total talenta dan materi,
aktivitas terbaru, top active learners, highest scoring); CRUD talenta,
detail progres, dan impor Excel/CSV; CRUD materi pengucapan, set ujian, dan
pertanyaan wawancara (dengan pengurutan dan aktif/nonaktif), plus impor massal
dengan template; serta profil admin.

Peningkatan setelah inti stabil (belum dijadwalkan): visualisasi fonem yang
salah, streak dan gamifikasi, rekomendasi latihan dari kelemahan, wawancara
per posisi kerja.

## 7. Kualitas dan non-fungsional

Sama dengan EduTracer: index dan paginasi cursor, cache Redis, error
problem+json, API berversi `/v1`, OpenAPI dicek di CI, `tracing`, graceful
shutdown, readiness yang juga memeriksa koneksi ke service AI, audit dependensi
di CI, serta test integrasi dengan database sungguhan (`sqlx::test`), pytest
untuk AI (dengan audio contoh kecil), Vitest dan Testing Library untuk admin,
dan widget test Flutter.

Khusus AI: model dimuat sekali saat start (bukan per request), inferensi
memakai thread pool terpisah, ukuran model Whisper bisa dikonfigurasi, dan
versi model dicatat di setiap hasil.

## 8. Tahapan

| Tahap | Isi |
|---|---|
| M0 Fondasi | Monorepo, Compose, scaffold keempat komponen, health check, proto awal, CI |
| M1 Organisasi & akun | Organisasi, user, login/refresh/logout, RLS, admin: login + CRUD talenta + impor |
| M2 Materi | CRUD dan impor materi pengucapan, set ujian, dan pertanyaan wawancara |
| M3 Penilaian pengucapan | Service AI PhonemeScorer, job runner, latihan fonem/kata/kalimat end-to-end |
| M4 Pre-test & ujian | Placement, sesi ujian, hasil dan analisis |
| M5 Percakapan & wawancara | Transcribe, LLM streaming, ringkasan sesi |
| M6 Profil, riwayat, dashboard | Statistik talenta dan analitik admin |
| M7 Pengerasan | Load test, observabilitas, review keamanan |

## 9. Diserahkan ke pembangun

- Struktur internal tiap komponen mengikuti konvensi idiomatis.
- Metode ekspor ONNX untuk Wav2vec2 dan pemilihan ukuran model Whisper default.
- Image object storage S3-compatible untuk lokal yang masih dipelihara.
- Detail UI mobile dan admin (Material 3 / MUI, lokalisasi id/en).
