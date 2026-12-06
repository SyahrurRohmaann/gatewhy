# Spec Delta — config

## Purpose

Menjamin batas body request memiliki satu sumber kebenaran di config aktif,
termasuk setelah hot reload, dan nilai limit yang tidak masuk akal (0)
ditolak sejak validasi.

### MODIFIED Requirements

#### Requirement: Body size limit from active config

The system SHALL enforce `[server].body_limit_mb` (in MiB) as the single
body-size limit for chat-completion requests, read from the active config
for each request so that a hot-reloaded value takes effect without restart.

##### Scenario: Valid configuration

- **WHEN** `body_limit_mb` is 16 or greater
- **THEN** the configuration passes validation

##### Scenario: Zero limit rejected

- **WHEN** `body_limit_mb` is 0
- **THEN** validation rejects the configuration with an error, and on reload the previous config remains active

##### Scenario: Raised limit applies after reload

- **WHEN** a request body previously exceeded the limit and the operator hot-reloads a config with a larger `body_limit_mb`
- **THEN** the same request body is accepted by the body-limit check (and proceeds to normal request handling)
