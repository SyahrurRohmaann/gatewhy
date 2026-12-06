# Spec Delta — proxy-routing

## Purpose

Memperluas bentuk `prompt` yang diterima legacy completions agar
selaras dengan dialek upstreamnya, tanpa mengubah endpoint lain.

### MODIFIED Requirements

#### Requirement: Legacy completions endpoint
The system SHALL expose `POST /v1/completions` requiring the gateway key, SHALL resolve the client `model` through the alias map, SHALL require a `prompt` field (non-empty string, non-empty array of strings, or non-empty array of token-id integers), SHALL support `stream: true` via the same SSE relay as chat completions, and SHALL NOT apply prompt injection.

##### Scenario: Token-id array prompt accepted

- **WHEN** a client posts a legacy completion with `prompt` as an array of token-id integers
- **THEN** upstream receives the array verbatim and the completion proceeds normally

##### Scenario: Mixed-type prompt array rejected

- **WHEN** a client posts `prompt` as an array mixing strings and integers
- **THEN** the system returns 400 with `error.code` = `missing_prompt`, without contacting upstream
