# Kontrak gRPC (api ⇄ ai)

- `ai/v1/*.proto` — layanan `Pronunciation`, `Speech`, `Conversation`.
- Health memakai protokol standar `grpc.health.v1.Health` (tidak didefinisikan ulang di sini).
- Perubahan harus kompatibel ke belakang: tambah field baru, jangan ubah nomor/tipe field yang ada.
- Regenerasi: `just gen-proto` (Rust lewat `build.rs`, Python lewat `grpcio-tools`).
