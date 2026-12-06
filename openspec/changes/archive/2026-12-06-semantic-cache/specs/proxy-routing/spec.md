# Spec Delta — proxy-routing

## Purpose

Semantic cache per-client untuk chat non-streaming teks:
embedding OpenAI-compatible, cosine di atas ambang alias,
isolasi ketat antar client.

### ADDED Requirements

#### Requirement: Per-client semantic response cache
The system SHALL, for chat requests whose alias enables the semantic cache with an embedding model configured, embed the conversation text via an OpenAI-compatible deployment (`POST {base_url}/v1/embeddings`) and look it up in a partition keyed by (client identity, alias): on a cosine-similarity hit at or above the alias threshold, the stored response SHALL be replayed without any chat upstream call (usage recorded with key name `semantic-cache`, headers `x-cache: HIT` and `x-semantic-cache: HIT`). Entries SHALL expire by the alias TTL. Streaming requests, requests with tools, and non-text content SHALL bypass the cache entirely. An embedding failure SHALL fall through to the normal path and never fail the client request. Answers SHALL never be served across different client identities.

##### Scenario: Paraphrase hits the cache
- **WHEN** a client asks a semantically identical question to one it asked before on the same alias (above threshold)
- **THEN** the stored answer is replayed and the chat upstream is not called again for that request

##### Scenario: Another client does not see the entry
- **WHEN** a different client identity asks the same question on the same alias
- **THEN** it is a miss and the chat upstream is called normally

##### Scenario: Embedding failure falls through
- **WHEN** the embeddings upstream errors
- **THEN** the chat request proceeds normally and can still succeed

##### Scenario: Streaming bypasses the cache
- **WHEN** a client posts `stream: true` to a semantic-cache alias
- **THEN** no embedding is requested and the stream is relayed live
