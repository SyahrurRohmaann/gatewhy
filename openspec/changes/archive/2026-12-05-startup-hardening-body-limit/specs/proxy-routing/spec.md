# Spec Delta — proxy-routing

## Purpose

Memastikan request yang melewati batas body aktif ditolak sebelum menyentuh
upstream, dan kegagalan konstruksi HTTP client pada startup dilaporkan
sebagai error terstruktur, bukan panic proses.

### ADDED Requirements

#### Requirement: Oversized request body rejected before upstream

The system SHALL reject a chat-completions request whose body exceeds the
active `body_limit_mb` with HTTP 413 and a JSON error body, without
contacting upstream.

##### Scenario: Body exceeds active limit

- **WHEN** a client sends a chat-completions body larger than the active `body_limit_mb`
- **THEN** the system returns HTTP 413 `body too large` and the upstream receives no request

#### Requirement: Startup client construction failure is structured

The system SHALL report an invalid upstream proxy URL or a failed HTTP
client build as a structured startup error identifying the offending
setting, without panicking.

##### Scenario: Invalid proxy URL at startup

- **WHEN** `[upstream.proxy].url` is not a parseable proxy URL
- **THEN** client construction returns an error naming the proxy URL setting, and no panic occurs
