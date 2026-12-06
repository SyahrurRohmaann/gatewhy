# Spec Delta — config

## Purpose

Kunci strategi seleksi per alias dengan nilai yang divalidasi.

### ADDED Requirements

#### Requirement: Per-alias selection strategy configuration

The system SHALL accept `[models.strategies]` mapping an alias to one of `weighted` (default), `round_robin`, `priority`, `least_busy`, or `lowest_latency`, and SHALL reject unknown strategy names at load (keeping the previous config on reload).

##### Scenario: Unknown strategy rejected

- **WHEN** a strategy value is not one of the known names
- **THEN** the configuration is rejected

##### Scenario: Default strategy

- **WHEN** an alias has no strategy entry
- **THEN** `weighted` selection is used for its deployments
