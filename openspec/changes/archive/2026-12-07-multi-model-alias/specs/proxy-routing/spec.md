# Spec Delta — proxy-routing

## Purpose

Kontrak alias multi-model/multi-dialek: satu nama publik dapat
dilayani deployment-deployment dengan dialek berbeda, dan
klien selalu melihat satu bentuk OpenAI.

### ADDED Requirements

#### Requirement: Multi-model alias serving
The system SHALL serve an alias whose resolved deployments span different model profiles and provider dialects through the existing per-deployment attempt machinery: each deployment is translated by its own adapter, fallback crosses deployments regardless of dialect, and every client-visible response (including streamed chunks) carries the public alias as `model` in OpenAI shape.

##### Scenario: Fallback crosses dialects
- **WHEN** an alias lists an OpenAI deployment first and an Anthropic deployment second, and the OpenAI deployment exhausts its attempts with failures
- **THEN** the request is served by the Anthropic deployment and the client receives an OpenAI-shaped completion naming the alias

##### Scenario: Alias name in responses
- **WHEN** any deployment of a multi-model alias serves a response
- **THEN** the response `model` field is the client-facing alias, never an upstream model name
