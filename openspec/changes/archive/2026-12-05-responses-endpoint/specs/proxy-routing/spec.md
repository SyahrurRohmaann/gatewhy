# Spec Delta — proxy-routing

## Purpose

Endpoint Responses sebagai passthrough streaming-capable, tanpa
menyentuh `instructions` klien.

### ADDED Requirements

#### Requirement: Responses endpoint

The system SHALL expose `POST /v1/responses` requiring the gateway key, SHALL resolve the client `model` through the alias map, SHALL require an `input` field to be present, SHALL support `stream: true` via the same SSE relay as chat completions, SHALL forward `instructions` verbatim, and SHALL NOT apply prompt injection.

##### Scenario: Non-streaming response

- **WHEN** a client posts a valid Responses body with a known alias
- **THEN** upstream receives the upstream model name and the client receives the response object with `model` rewritten to the alias

##### Scenario: Streaming response events

- **WHEN** a client posts a streaming Responses request
- **THEN** events are relayed with model rewrite on events that carry `model`, other events verbatim, ending with `[DONE]`

##### Scenario: Missing input rejected

- **WHEN** a Responses body has no `input` field
- **THEN** the system returns 400 with `error.code` = `missing_input` and `error.param` = `"input"`, without contacting upstream

##### Scenario: Instructions untouched

- **WHEN** a Responses body carries `instructions`
- **THEN** upstream receives them exactly as sent by the client
