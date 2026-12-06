# Spec Delta

## Purpose

Menangani siklus hidup reverse proxy HTTP untuk API OpenAI-compatible: autentikasi klien, penerusan request, streaming dan non-streaming, pelestarian status dan header upstream, serta endpoint health. Ini adalah permukaan komunikasi antara klien dan gateway.

## ADDED Requirements

### Requirement: Gateway authentication
The system SHALL require a client to present `Authorization: Bearer <gateway-key>` on chat-completions and models endpoints, and SHALL return HTTP 401 when the token is missing or does not match the configured gateway key.

#### Scenario: Valid gateway key
- **WHEN** a client sends a valid gateway key on the chat-completions endpoint
- **THEN** the request proceeds to upstream routing

#### Scenario: Missing or wrong key
- **WHEN** a client sends no Authorization header or a mismatched key
- **THEN** the system returns HTTP 401 with a JSON error body and does not contact upstream

### Requirement: Health endpoint unauthenticated
The system SHALL expose `GET /healthz` without authentication and SHALL return HTTP 200 with body `ok` when the process is serving.

#### Scenario: Health check
- **WHEN** any client calls GET /healthz
- **THEN** the system returns HTTP 200 with body `ok`

### Requirement: Model alias resolution
The system SHALL resolve a client-supplied model name through the configured alias map before routing, and SHALL reject an unknown alias with HTTP 400.

#### Scenario: Known alias
- **WHEN** a client requests model "vip-model" and the alias map maps it to "real-model-name"
- **THEN** the upstream request uses "real-model-name" as the model field

#### Scenario: Unknown alias
- **WHEN** a client requests a model name that is not in the alias map and no default is configured
- **THEN** the system returns HTTP 400 with a JSON error body and does not contact upstream

#### Scenario: Upstream model name rewritten back in response
- **WHEN** an upstream response carries the real model name in its body or streaming chunks
- **THEN** the system rewrites the model field back to the alias the client used

### Requirement: Streaming proxy passthrough
The system SHALL forward `stream: true` requests to upstream and relay the SSE response to the client byte-for-byte, preserving the `Content-Type: text/event-stream` header, modifying only the `model` field within each data chunk when alias rewriting applies.

#### Scenario: Streaming response relayed
- **WHEN** upstream returns a 200 with a text/event-stream body
- **THEN** the client receives the stream unmodified apart from any model-field rewrite, ending with the upstream `[DONE]` marker

#### Scenario: Malformed SSE chunk
- **WHEN** a streaming chunk cannot be parsed as JSON
- **THEN** the chunk is forwarded unchanged so the upstream stream is never corrupted by the proxy

### Requirement: Non-streaming proxy
The system SHALL forward non-streaming chat-completions requests and return the upstream JSON response body, status code, and selected headers (including `x-request-id` and rate-limit headers) to the client.

#### Scenario: Non-streaming chat completion
- **WHEN** a client sends a non-streaming chat-completions request
- **THEN** the client receives the upstream JSON body and status code, with the model field rewritten to the alias if applicable

### Requirement: 503 when pool exhausted
The system SHALL return HTTP 503 with a JSON error when no key can serve a request because all keys are on cooldown or retired.

#### Scenario: All keys unavailable
- **WHEN** every key is on cooldown or retired and a chat request arrives
- **THEN** the system returns HTTP 503 without contacting upstream
