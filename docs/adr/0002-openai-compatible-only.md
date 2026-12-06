# ADR-0002 — Hanya dialek OpenAI ke upstream

- Status: Accepted
- Konteks: Brief meminta adapter untuk OpenAI-compatible, Anthropic, Gemini,
  Azure OpenAI, dan Bedrock. Implementasi awal terkunci pada satu permukaan:
  upstream yang berbicara dialek OpenAI (`/v1/chat/completions`).

## Keputusan

Gateway hanya berbicara dialek OpenAI ke upstream. Variasi provider
OpenAI-compatible (vLLM, Ollama, LM Studio, Together, Groq, DeepSeek,
OpenRouter, Mistral, dll.) ditangani lewat `[upstream].base_url` + alias model.

Tidak ada translasi wire-format (OpenAI ⇄ Anthropic Messages/Gemini), tidak
ada Azure deployment/`api-version`, tidak ada SigV4 Bedrock. Menambahkannya
wajib lewat ADR baru yang merevisi keputusan ini + OpenSpec change dengan
golden-file tests per format (roadmap tahap 5).

## Konsekuensi

- Field request tak dikenal diteruskan apa adanya (`serde_json::Value`) —
  kompatibilitas ke depan untuk semua provider se-dialek.
- Endpoint native Anthropic `POST /v1/messages` **tidak** tersedia sampai
  revisi ADR ini. Jangan mengimplementasikan setengah translasi di `proxy.rs`.
