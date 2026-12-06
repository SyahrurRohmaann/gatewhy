# Spec Delta — config

## Purpose

Kunci konfigurasi baru untuk resolusi cooldown dan jeda antar-attempt,
dengan validasi yang menolak nilai yang tidak masuk akal.

### ADDED Requirements

#### Requirement: Retry timing configuration

The system SHALL accept `[upstream].max_cooldown_secs`, `[upstream].retry_backoff_base_ms`, and `[upstream].retry_backoff_max_ms` with defaults 1800, 100, and 2000 respectively, and SHALL reject configurations where `max_cooldown_secs` or `retry_backoff_base_ms` is 0, or where `retry_backoff_max_ms` is smaller than `retry_backoff_base_ms`.

##### Scenario: Defaults apply

- **WHEN** the new keys are absent from the config
- **THEN** values 1800 / 100 / 2000 are used

##### Scenario: Invalid relation rejected

- **WHEN** `retry_backoff_max_ms` is smaller than `retry_backoff_base_ms`
- **THEN** the configuration is rejected at load, and on reload the previous config remains active
