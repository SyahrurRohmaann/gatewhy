# Spec Delta — config

## Purpose

Harga per model dan budget per identitas sebagai konfigurasi eksplisit.

### ADDED Requirements

#### Requirement: Pricing and budget configuration

The system SHALL accept `[pricing]` entries mapping an upstream model name to `{ prompt_per_1k_micro_usd, completion_per_1k_micro_usd }`, and optional `budget_usd_micro` on the master `[auth]` section and per client key, rejecting a zero budget. Models without a pricing entry SHALL be recorded as unpriced (cost 0).

##### Scenario: Zero budget rejected
- **WHEN** `budget_usd_micro` is 0
- **THEN** the configuration is rejected at load, keeping the previous config on reload

##### Scenario: Unpriced model allowed
- **WHEN** requests use a model with no pricing entry and no budget is set
- **THEN** usage is recorded with cost 0 and an unpriced marker
