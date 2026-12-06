# Spec Delta — proxy-routing

## Purpose

Deployment ber-provider anthropic dilayani lewat adapter Messages;
streaming ke sana ditolak eksplisit sampai change berikutnya.

### ADDED Requirements

#### Requirement: Anthropic deployment translation

The system SHALL, for deployments with `provider = "anthropic"`, translate OpenAI chat requests into Anthropic Messages requests and translate non-streaming Messages responses back into OpenAI-shaped completions. It SHALL reject `stream: true` requests targeting such deployments with HTTP 400 `streaming_not_supported` before contacting upstream. Unknown content parts (non-text) in translated requests SHALL be rejected with 400 `unsupported_content` rather than silently dropped.

##### Scenario: Chat completion via Anthropic deployment

- **WHEN** a client posts a chat completion whose alias resolves to an anthropic deployment
- **THEN** upstream receives a Messages-formatted request and the client receives an OpenAI-shaped completion with the alias restored

##### Scenario: Streaming to Anthropic rejected

- **WHEN** a client posts `stream: true` resolving to an anthropic deployment
- **THEN** the system returns 400 `streaming_not_supported` and upstream receives nothing

#### Requirement: Native Messages endpoint

The system SHALL expose `POST /v1/messages` requiring the gateway key, resolving `model` as a gateway alias to a deployment, and forwarding the body to that deployment in its native dialect. A model that does not resolve SHALL return 400 `unknown_model_alias`.

##### Scenario: Native messages forwarded

- **WHEN** a client posts to `/v1/messages` with an alias resolving to an anthropic deployment
- **THEN** upstream receives the Messages-shaped body with Anthropic auth headers
