# Spec Delta — proxy-routing

## Purpose

Konsol di belakang login sesi (token gateway yang sama), share
publik yang memang dirancang untuk dibagikan.

### MODIFIED Requirements

#### Requirement: Web console at root
The system SHALL serve an HTML console page at `GET /` (embedded in the binary) that renders live pool state from the existing `/metrics` exposition and liveness from `/healthz`, refreshing periodically and indicating unreachability honestly when fetches fail. Console pages SHALL require a valid console session (see Console login requirement); unauthenticated browser requests SHALL be redirected to `/login`.

##### Scenario: Console loads with live data
- **WHEN** an operator opens `/` on a running gateway that has healthy pool keys
- **THEN** the page shows the gateway-ok strip, one row per pool key with its state, and per-alias request counts from the metrics exposition

##### Scenario: Gateway unreachable is stated
- **WHEN** the metrics/health fetches fail
- **THEN** the status strip reads unreachable instead of showing stale numbers as if live

##### Scenario: Unauthenticated console visit redirects to login
- **WHEN** a browser without a valid session cookie requests `/` (or another console page)
- **THEN** the system answers 302 to `/login` carrying the original path as `next`

### ADDED Requirements

#### Requirement: Console login session
The system SHALL accept `POST /login` with a gateway token (master key or a valid, unexpired client key) and establish a server-side session returned as an HttpOnly `gw_session` cookie (24h expiry, SameSite=Lax). Failed logins SHALL answer 401 with a generic message. `POST /logout` SHALL destroy the session server-side. The session cookie SHALL NOT be accepted as an API credential anywhere else.

##### Scenario: Valid token logs in
- **WHEN** a client posts the master token to `/login`
- **THEN** it receives a session cookie and subsequent console pages load

##### Scenario: Invalid token rejected generically
- **WHEN** a client posts a wrong or expired token
- **THEN** the system answers 401 without revealing which check failed

#### Requirement: Persistent admin-created shares
The system SHALL let master/admin identities create shares (`POST /_admin/v1/shares`) capturing an immutable, secret-free snapshot of the listed aliases' resolution (upstream model, base_url, deployments without keys, strategy, context limits), persisted to disk so shares survive restarts. Only master/admin may create or revoke. Reading a share at `GET /share/{id}` SHALL NOT require authentication: anyone who knows the id can read the (secret-free) snapshot; revoked, expired, malformed, or unknown shares SHALL answer 404.

##### Scenario: Share survives restart
- **WHEN** a share is created and the gateway restarts
- **THEN** `GET /share/{id}` still serves the same snapshot

##### Scenario: Non-admin cannot create
- **WHEN** a member/viewer identity posts to the shares endpoint
- **THEN** the system returns 403 and no share is written

##### Scenario: Snapshot contains no secrets
- **WHEN** a share created from a config with pool keys is read back
- **THEN** neither JSON nor HTML contains any API key, token, or system prompt value

##### Scenario: Public read without login
- **WHEN** an unauthenticated client requests a valid share
- **THEN** the system serves the snapshot (HTML, or JSON with `?format=json`)

##### Scenario: Revoke removes the share
- **WHEN** an admin deletes a share and it is read afterwards
- **THEN** the system returns 404
