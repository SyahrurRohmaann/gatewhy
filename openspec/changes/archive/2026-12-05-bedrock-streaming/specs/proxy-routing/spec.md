# Spec Delta — proxy-routing

## Purpose

Streaming Bedrock dilayani lewat dekoding framing event-stream
biner AWS dan translasi event Converse, di atas relay bersama.

### MODIFIED Requirements

#### Requirement: Bedrock deployment translation

The system SHALL, for deployments with `provider = "bedrock"`, translate OpenAI chat requests into Bedrock Converse requests (system messages into `system`, sampling fields into `inferenceConfig`) and translate responses back into OpenAI-shaped completions. Requests SHALL be signed with AWS SigV4 using the pool key in `accessKeyId:secretAccessKey` form and the deployment's configured `region` (required by validation); a malformed pool key SHALL be rejected with 503 `upstream_key_malformed` before upstream contact. Unknown content parts (non-text) SHALL be rejected with 400 `unsupported_content` rather than silently dropped. For streaming requests it SHALL decode the AWS binary event-stream framing and translate Converse events into OpenAI chunks; a mid-stream Bedrock exception SHALL surface as one structured terminal error chunk and end the stream without `[DONE]`.

##### Scenario: Chat completion via Bedrock deployment
- **WHEN** a client posts a chat completion whose alias resolves to a bedrock deployment
- **THEN** upstream receives a Converse request at the model-scoped URL with a valid SigV4 `Authorization` header and the client receives an OpenAI-shaped completion with the alias restored

##### Scenario: Streaming completion via Bedrock deployment
- **WHEN** a client posts `stream: true` resolving to a bedrock deployment
- **THEN** the client receives OpenAI-shaped chunks (model rewritten to the alias) ending with `[DONE]`, and usage from the terminal Converse event is recorded when present

##### Scenario: Mid-stream Bedrock exception
- **WHEN** the upstream Bedrock stream emits an exception event
- **THEN** the client receives one structured terminal error chunk, the stream ends without `[DONE]`, and no usage is recorded for the partial stream

##### Scenario: Malformed Bedrock pool key
- **WHEN** a bedrock deployment's pool key is not in `accessKeyId:secretAccessKey` form
- **THEN** the system returns 503 `upstream_key_malformed` and upstream receives nothing
