# Spec Delta — proxy-routing

## Purpose

Streaming Anthropic diterjemahkan event-per-event menjadi chunk
OpenAI, dengan invariant relay yang sudah ada tidak berubah.

### MODIFIED Requirements

#### Requirement: Anthropic deployment translation

The system SHALL, for deployments with `provider = "anthropic"`, translate OpenAI chat requests into Anthropic Messages requests and translate non-streaming Messages responses back into OpenAI-shaped completions. For streaming requests it SHALL translate Messages events into OpenAI chunks. Unknown content parts (non-text) in translated non-streaming requests SHALL be rejected with 400 `unsupported_content` rather than silently dropped.

##### Scenario: Chat completion via Anthropic deployment
- **WHEN** a client posts a chat completion whose alias resolves to an anthropic deployment
- **THEN** upstream receives a Messages-formatted request and the client receives an OpenAI-shaped completion with the alias restored

##### Scenario: Streaming completion via Anthropic deployment
- **WHEN** a client posts `stream: true` resolving to an anthropic deployment
- **THEN** the client receives OpenAI-shaped chunks (model rewritten to the alias) ending with `[DONE]`, and usage from the terminal Messages event is recorded
