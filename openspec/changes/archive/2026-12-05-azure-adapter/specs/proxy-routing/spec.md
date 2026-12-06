# Spec Delta — proxy-routing

## Purpose

Deployment Azure OpenAI dilayani lewat adapter khusus URL+auth
tanpa translasi body.

### ADDED Requirements

#### Requirement: Azure deployment addressing

The system SHALL, for deployments with `provider = "azure"`, address upstream at `{base_url}/openai/deployments/{deployment}/{path}?api-version={version}`, authenticating with the `api-key` header and no Bearer token. The request and response bodies SHALL pass through verbatim (OpenAI dialect), and streaming SHALL be supported via the existing SSE relay. `deployment` defaults to the deployment's `upstream_model` and `version` defaults to a stated constant, both overridable in config.

##### Scenario: Chat completion via Azure deployment
- **WHEN** a client posts a chat completion whose alias resolves to an azure deployment
- **THEN** upstream receives the OpenAI-shaped body at the deployment-scoped URL with `api-key` auth and the configured `api-version`

##### Scenario: Streaming via Azure deployment
- **WHEN** a client posts `stream: true` resolving to an azure deployment
- **THEN** the client receives the SSE stream with `model` rewritten to the alias and usage recorded as for OpenAI deployments
