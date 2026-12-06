# Spec Delta — config

## Purpose

Konfigurasi cache respons opsional, mati secara default.

### ADDED Requirements

#### Requirement: Response cache configuration

The system SHALL accept `[cache] { enabled (default false), ttl_secs (default 300), max_entries (default 1024) }`, rejecting zero ttl_entries values (ttl_secs/max_entries must be at least 1 when set). When disabled, behavior SHALL be exactly as before this change.

##### Scenario: Disabled by default

- **WHEN** `[cache]` is absent
- **THEN** no response is ever served from cache and no `x-cache` header is added

##### Scenario: Invalid zero rejected

- **WHEN** `ttl_secs` or `max_entries` is 0
- **THEN** the configuration is rejected at load, keeping the previous config on reload
