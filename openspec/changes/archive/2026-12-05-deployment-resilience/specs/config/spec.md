# Spec Delta — config

## Purpose

Kunci circuit breaker dan timeout opsional per deployment.

### ADDED Requirements

#### Requirement: Per-deployment resilience configuration

The system SHALL accept optional per-deployment `circuit = { failure_threshold, open_secs }` and `request_timeout_secs` / `connect_timeout_secs` overrides, rejecting zero values for any of them. Absent overrides use defaults (threshold 5, open 30s) and the global `[upstream]` timeouts.

##### Scenario: Invalid breaker values rejected

- **WHEN** a deployment sets `failure_threshold = 0` or `open_secs = 0`
- **THEN** the configuration is rejected at load, keeping the previous config on reload

##### Scenario: Request timeout override applies

- **WHEN** a deployment sets `request_timeout_secs` smaller than the global value
- **THEN** requests forwarded to that deployment observe the smaller timeout
