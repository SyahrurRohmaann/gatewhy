# Spec Delta — proxy-routing

## Purpose

Deployment Gemini dilayani lewat translasi generateContent dua arah
termasuk streaming, di atas relay SSE bersama.

### MODIFIED Requirements

#### Requirement: Anthropic deployment translation

The system SHALL, for deployments with `provider = "anthropic"`, translate OpenAI chat requests into Anthropic Messages requests and translate non-streaming Messages responses back into OpenAI-shaped completions. For streaming requests it SHALL translate Messages events into OpenAI chunks. Unknown content parts (non-text) in translated non-streaming requests SHALL be rejected with 400 `unsupported_content` rather than silently dropped.

##### Scenario: Chat completion via Anthropic deployment
- **WHEN** a client posts a chat completion whose alias resolves to an anthropic deployment
- **THEN** upstream receives a Messages-formatted request and the client receives an OpenAI-shaped completion with the alias restored

##### Scenario: Streaming completion via Anthropic deployment
- **WHEN** a client posts `stream: true` resolving to an anthropic deployment
- **THEN** the client receives OpenAI-shaped chunks (model rewritten to the alias) ending with `[DONE]`, and usage from the terminal Messages event is recorded

### ADDED Requirements

#### Requirement: Gemini deployment translation

The system SHALL, for deployments with `provider = "gemini"`, translate OpenAI chat requests into Gemini `generateContent` requests (system messages into `systemInstruction`, sampling fields into `generationConfig`) and translate responses back into OpenAI-shaped completions, authenticating with the `x-goog-api-key` header. Unknown content parts (non-text) SHALL be rejected with 400 `unsupported_content` rather than silently dropped. For streaming requests it SHALL translate `streamGenerateContent` events into OpenAI chunks.

##### Scenario: Chat completion via Gemini deployment
- **WHEN** a client posts a chat completion whose alias resolves to a gemini deployment
- **THEN** upstream receives a `generateContent` request at the model-scoped URL with `x-goog-api-key` auth and the client receives an OpenAI-shaped completion with the alias restored

##### Scenario: Streaming completion via Gemini deployment
- **WHEN** a client posts `stream: true` resolving to a gemini deployment
- **THEN** the client receives OpenAI-shaped chunks (model rewritten to the alias) ending with `[DONE]`, and usage from the terminal event is recorded when present
