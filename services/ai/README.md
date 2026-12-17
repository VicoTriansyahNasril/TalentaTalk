# services/ai

Service inferensi AI TalentaTalk (Python 3.13, gRPC, **stateless**: tidak punya akses database).

- `uv sync` lalu `uv run talentatalk-ai` (port `AI_GRPC_ADDR`, default 50051)
- `uv run pytest`, `uv run ruff check . && uv run ruff format --check .`
- Stub gRPC di `src/talentatalk_ai/proto` dihasilkan dari `contracts/proto`: `./scripts/gen_proto.sh`

## Penilaian pengucapan (`ai.v1.Pronunciation/Score`)

`PhonemeScorer` = *recognizer* (bisa diganti) + tokenizer IPA + alignment edit distance
(`src/talentatalk_ai/pronunciation/`). Recognizer dipilih dengan `SCORER_PROVIDER`:

| Provider | Isi | Dependensi | Dipakai untuk |
|---|---|---|---|
| `heuristic` (default) | Placeholder deterministik: klip dibagi satu jendela per fonem target; jendela sunyi = fonem terlewat, jendela bersuara = benar. **Bukan penilaian sungguhan.** `model_version = heuristic-energy-v1` | tidak ada (stdlib) | dev, CI, uji E2E |
| `wav2vec2` | Wav2Vec2 CTC yang mengenali fonem yang benar-benar diucapkan | extra opsional `wav2vec2` (torch, transformers, numpy) | staging/produksi |

Input: WAV PCM 16-bit (mono; stereo di-*downmix*), `target_ipa` wajib (G2P dari teks belum ada).
Audio/IPA yang tidak valid → `INVALID_ARGUMENT`. Inferensi berjalan di thread pool
(`MAX_WORKERS`, default 4), model dimuat sekali sebelum health melaporkan `SERVING`.

### Mengaktifkan model asli (wav2vec2)

Belum dijalankan di repo ini (butuh unduhan besar); kodenya ada di `pronunciation/wav2vec2.py`
dan hanya di-*import* saat `SCORER_PROVIDER=wav2vec2`.

1. Pasang dependensi opsional (±2 GB untuk torch CPU):
   `uv sync --extra wav2vec2`
2. Set environment (di `.env` root atau shell):

   ```
   SCORER_PROVIDER=wav2vec2
   WAV2VEC2_MODEL=bookbot/wav2vec2-ljspeech-gruut   # default; ±380 MB, diunduh dari Hugging Face saat start
   WAV2VEC2_DEVICE=cpu                              # atau cuda / mps
   ```

   Model disimpan di cache Hugging Face (`HF_HOME`, default `~/.cache/huggingface`). Untuk server
   tanpa internet, unduh dulu lalu set `HF_HUB_OFFLINE=1`.
3. `uv run talentatalk-ai` — log start menampilkan `scorer=wav2vec2:bookbot/wav2vec2-ljspeech-gruut`.
   Tanpa dependensi opsional, service berhenti dengan pesan `run uv sync --extra wav2vec2`.

Model `bookbot/wav2vec2-ljspeech-gruut` (model v1) mengeluarkan fonem bahasa Inggris dalam
inventaris IPA gruut; IPA materi sebaiknya memakai simbol yang sama (mis. `ɹ`, `oʊ`, `eɪ`).
Ekspor ONNX (desain §5.1) adalah optimasi berikutnya di balik antarmuka `PhonemeRecognizer` yang sama.

Variabel lain: `HEURISTIC_SILENCE_RMS` (default 500, ambang energi provider heuristik).

## Percakapan & transkripsi (`ai.v1.Conversation`)

`Transcribe` (rekaman → teks + durasi bicara + WPM), `Reply` (stream balasan; riwayat lengkap
dikirim pemanggil, service tetap stateless) dan `Summarize` (ringkasan sesi). Prompt berversi
(`PROMPT_VERSION = conv-v1`, `src/talentatalk_ai/conversation/prompts.py`). Tata bahasa dicek
dengan aturan deterministik (`conversation/grammar.py`) ditambah keluaran LLM.

| Variabel | Nilai | Keterangan |
|---|---|---|
| `LLM_PROVIDER` | `fake` (default), `ollama`, `gemini` | `fake` = balasan templat deterministik, `model_version = fake-llm-v1/…` (**mode uji**). Ollama/Gemini untuk JSON percakapan belum disambungkan (setelah M7). |
| `FAKE_LLM_DELAY_MS` | default 40 | jeda antar potongan stream dari provider `fake` |
| `SPEECH_PROVIDER` | `fake` (default), `whisper` | `fake` mengukur durasi bicara dari energi audio dan mengisi teks placeholder (`fake-stt-v1`). `whisper` = faster-whisper, extra opsional (`uv sync --extra whisper`, model diunduh saat start; belum dijalankan di repo ini). |
| `WHISPER_MODEL`, `WHISPER_DEVICE` | `small`, `cpu` | hanya untuk `whisper` |
