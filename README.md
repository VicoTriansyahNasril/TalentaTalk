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
- Aplikasi mobile akan membaca materi lewat `/v1/catalog/*` (hanya materi aktif, milik organisasi
  sendiri + global) mulai M3.

## Status

- **M0 (fondasi)** selesai: kerangka keempat bagian, health check, kontrak awal, dan CI.
- **M1 (organisasi & akun)** selesai: login (JWT ES256 15 menit + refresh token berotasi),
  Row-Level Security per organisasi, manajemen organisasi untuk admin platform, manajemen dan
  impor talenta untuk admin organisasi, serta login/logout di aplikasi mobile.
- **M2 (materi)** kode selesai: materi pengucapan, set ujian, topik percakapan dan pertanyaan
  wawancara (CRUD, aktif/nonaktif, pengurutan atomik, impor massal dengan templat) di API dan
  dashboard admin, plus katalog baca-saja untuk talenta. Tes integrasi API (butuh Postgres) dan
  uji end-to-end belum dijalankan.

Tahapan berikutnya ada di dokumen desain §8.
