# Spec Delta — proxy-routing

## Purpose

Endpoint legacy completions sebagai passthrough streaming-capable
dengan mesin yang sama seperti chat, minus prompt injection.

### ADDED Requirements

#### Requirement: Legacy completions endpoint

The system SHALL expose `POST /v1/completions` requiring the gateway key, SHALL resolve the client `model` through the alias map, SHALL require a `prompt` field (string or array of strings), SHALL support `stream: true` via the same SSE relay as chat completions, and SHALL NOT apply prompt injection.

##### Scenario: Non-streaming completion

- **WHEN** a client posts a valid legacy completion body with a known alias
- **THEN** upstream receives the upstream model name and the client receives the completion with `model` rewritten to the alias

##### Scenario: Streaming completion

- **WHEN** a client posts a streaming legacy completion
- **THEN** chunks are relayed with model rewrite and upstream is asked for final usage unless the client set `include_usage` explicitly

##### Scenario: Missing prompt rejected

- **WHEN** a completions body has no `prompt` field
- **THEN** the system returns 400 with `error.code` = `missing_prompt` and `error.param` = `"prompt"`, without contacting upstream
