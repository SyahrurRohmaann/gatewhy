# Spec Delta — config

## Purpose

Limit laju opsional per identitas klien.

### ADDED Requirements

#### Requirement: Per-client rate limit configuration

The system SHALL accept optional `rate_limit = { requests_per_minute?, tokens_per_minute?, max_concurrency? }` on each client key and on the master `[auth]` section, rejecting zero values. Absent limits SHALL mean unlimited.

##### Scenario: Invalid limit rejected
- **WHEN** any configured limit is 0
- **THEN** the configuration is rejected at load, keeping the previous config on reload

##### Scenario: Absent means unlimited
- **WHEN** no rate limit is configured for an identity
- **THEN** its requests are never rate-limited by this mechanism
