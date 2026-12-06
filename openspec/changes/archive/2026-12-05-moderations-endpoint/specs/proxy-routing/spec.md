# Spec Delta — proxy-routing

## Purpose

Endpoint moderations sebagai passthrough JSON dengan model opsional.

### ADDED Requirements

#### Requirement: Moderations endpoint

The system SHALL expose `POST /v1/moderations` requiring the gateway key, SHALL require an `input` field (string or array of strings), SHALL resolve `model` through the alias map only when the client sends one, SHALL forward the request without a `model` field when the client sent none, and SHALL NOT apply prompt injection or streaming.

##### Scenario: Moderation without model

- **WHEN** a client posts a moderation body without `model`
- **THEN** upstream receives the body without a `model` field and the moderation result is returned to the client

##### Scenario: Moderation with alias model

- **WHEN** a client posts a moderation body with a known alias as `model`
- **THEN** upstream receives the upstream model name

##### Scenario: Missing input rejected

- **WHEN** a moderations body has no `input` field
- **THEN** the system returns 400 with `error.code` = `missing_input` and `error.param` = `"input"`, without contacting upstream
