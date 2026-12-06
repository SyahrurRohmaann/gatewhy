# Spec Delta — proxy-routing

## Purpose

Identitas klien menentukan model mana yang boleh dipakai dan terlihat.

### ADDED Requirements

#### Requirement: Client identity and model allowlist

The system SHALL authenticate each request as either the master gateway key or one client key (unexpired), carrying that identity into usage records. A client key with `allowed_models` SHALL be rejected with 403 `model_not_allowed` (param `"model"`) for aliases outside its list, and `GET /v1/models` SHALL list only permitted aliases for that identity. The master key SHALL retain full access.

##### Scenario: Client key within allowlist

- **WHEN** a client key requests an alias in its allowed_models
- **THEN** the request proceeds normally and usage records carry its name

##### Scenario: Client key outside allowlist

- **WHEN** a client key requests an alias not in its allowed_models
- **THEN** the system returns 403 with `error.code` = `model_not_allowed` and upstream is not contacted

##### Scenario: Expired client key rejected

- **WHEN** a client key's `expires_at` is in the past
- **THEN** authentication fails with 401 `invalid_api_key`

##### Scenario: Models list filtered

- **WHEN** a client key with allowlist calls `GET /v1/models`
- **THEN** only its permitted configured aliases are listed
