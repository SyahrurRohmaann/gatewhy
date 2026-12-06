# Tasks — Array Token-Id untuk Prompt Completions

- [x] 1.1 `prompt.rs`: `has_completion_prompt(body)` — string | array string | array u64, non-kosong; unit test
- [x] 1.2 `proxy.rs`: handler completions memakai helper baru (embeddings/moderations tidak berubah)
- [x] 1.3 E2E: `prompt: [464, 2068, 0]` mencapai upstream apa adanya; array campuran tetap 400
- [x] 1.4 Gerbang penuh hijau (54 unit + 45 e2e + live-skip); design change completions-endpoint diberi catatan koreksi

## Workflow follow-up

- Archive setelah hijau.
