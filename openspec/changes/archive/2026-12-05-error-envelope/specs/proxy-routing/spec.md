# Spec Delta — proxy-routing

## Purpose

Error yang dihasilkan gateway sendiri memakai envelope lengkap ala
OpenAI sehingga klien dapat bercabang pada `code`/`param` secara
terprogram. Body error upstream yang diteruskan tidak diubah.

### MODIFIED Requirements

#### Requirement: Gateway-generated error envelope

The system SHALL shape every error it generates itself as `{"error": {"message": ..., "type": ..., "code": ..., "param": ...}}` with `param` present as `null` when no specific field is at fault, and SHALL leave upstream error bodies passed through unchanged.

##### Scenario: Authentication failure

- **WHEN** a client presents no or a wrong gateway key
- **THEN** the response is 401 with `error.code` = `invalid_api_key` and `error.param` = null, and upstream is not contacted

##### Scenario: Unknown model alias names its parameter

- **WHEN** a client requests an unconfigured model alias
- **THEN** the response is 400 with `error.code` = `unknown_model_alias` and `error.param` = `"model"`

##### Scenario: Missing messages names its parameter

- **WHEN** a chat request body has no `messages` array
- **THEN** the response is 400 with `error.param` = `"messages"`

##### Scenario: Rate limit fallback is coded

- **WHEN** all attempts are rate limited and no upstream error body is available to pass through
- **THEN** the synthetic 429 carries `error.code` = `rate_limit_exceeded`

##### Scenario: Upstream passthrough untouched

- **WHEN** an upstream error response is passed through to the client
- **THEN** its body is forwarded byte-for-byte as before this change
