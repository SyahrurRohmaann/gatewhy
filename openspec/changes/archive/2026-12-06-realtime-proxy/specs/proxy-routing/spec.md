# Spec Delta — proxy-routing

## Purpose

Endpoint Realtime WebSocket: proxy transparan dua arah untuk
deployment OpenAI-compatible dengan auth+alias gateway.

### ADDED Requirements

#### Requirement: Realtime WebSocket proxy
The system SHALL expose `GET /v1/realtime?model=<alias>` as a WebSocket upgrade endpoint guarded by the same gateway authentication, model allowlist, and IP allowlist as HTTP paths. It SHALL serve only OpenAI-compatible deployments: the first eligible deployment (in the alias's strategy order) is chosen once, one pool key from it authenticates the whole session (sticky), and text/binary frames are forwarded verbatim in both directions to `{base_url}/v1/realtime?model=<upstream_model>`. Usage from `response.done` events carrying `response.usage` SHALL be recorded once per such event.

##### Scenario: Session proxied end to end
- **WHEN** an authenticated client upgrades with a known alias
- **THEN** frames flow in both directions between client and upstream for the life of the session

##### Scenario: Unauthenticated upgrade rejected
- **WHEN** the Authorization header is missing or invalid
- **THEN** the system returns 401 and no WebSocket upgrade occurs

##### Scenario: No OpenAI-compatible deployment
- **WHEN** the alias resolves only to non-OpenAI-compatible deployments
- **THEN** the system returns 400 `realtime_not_supported` before any upgrade
