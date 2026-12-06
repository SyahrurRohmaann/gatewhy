# Spec Delta — proxy-routing

## Purpose

Share persisten: hanya admin yang membuat/mencabut; halaman
baca read-only tanpa secret; snapshot immutable yang survive
restart.

### ADDED Requirements

#### Requirement: Persistent admin-created shares
The system SHALL let master/admin identities create shares (`POST /_admin/v1/shares`) capturing an immutable, secret-free snapshot of the listed aliases' resolution (upstream model, base_url, deployments without keys, strategy, context limits), persisted to disk so shares survive restarts. Only master/admin may create or revoke; reads require any authenticated gateway identity. Revoked, expired, malformed, or unknown shares SHALL answer 404.

##### Scenario: Share survives restart
- **WHEN** a share is created and the gateway restarts
- **THEN** `GET /share/{id}` still serves the same snapshot

##### Scenario: Non-admin cannot create
- **WHEN** a member/viewer identity posts to the shares endpoint
- **THEN** the system returns 403 and no share is written

##### Scenario: Snapshot contains no secrets
- **WHEN** a share created from a config with pool keys is read back
- **THEN** neither JSON nor HTML contains any API key, token, or system prompt value

##### Scenario: Revoke removes the share
- **WHEN** an admin deletes a share and it is read afterwards
- **THEN** the system returns 404
