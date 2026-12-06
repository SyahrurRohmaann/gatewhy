# Spec Delta — proxy-routing

## Purpose

Endpoint embeddings OpenAI-compatible memakai auth, alias, pool, dan
relay yang sama dengan chat — tanpa prompt injection.

### ADDED Requirements

#### Requirement: Embeddings endpoint

The system SHALL expose `POST /v1/embeddings` requiring the gateway key, SHALL resolve the client `model` through the alias map, SHALL require an `input` field (string or array), SHALL NOT apply prompt injection, and SHALL relay the upstream JSON response with the model field rewritten back to the client alias.

##### Scenario: Successful embedding request

- **WHEN** a client posts a valid embeddings body with a known alias
- **THEN** upstream receives the upstream model name and the client receives the embedding data with `model` rewritten to the alias

##### Scenario: Missing input rejected

- **WHEN** an embeddings body has no `input` field
- **THEN** the system returns 400 with `error.code` = `missing_input` and `error.param` = `"input"`, without contacting upstream

##### Scenario: Unauthenticated rejected

- **WHEN** an embeddings request has no valid gateway key
- **THEN** the system returns 401 `invalid_api_key` without contacting upstream
