# Spec Delta — config

## Purpose

Knob policy opsional per deployment dan per key untuk steps,
concurrency, dan context window.

### ADDED Requirements

#### Requirement: Per-deployment policy knobs

The system SHALL accept optional per-deployment `max_attempts`, `max_concurrency`, and `max_context_tokens`, and optional per-key `max_concurrency`, rejecting zero values for any of them at load (previous config remains on reload). Absent knobs SHALL mean unlimited / global defaults, preserving current behavior.

##### Scenario: Zero knob rejected

- **WHEN** any of the new knobs is set to 0
- **THEN** the configuration is rejected

##### Scenario: Absent knobs keep legacy behavior

- **WHEN** none of the new knobs is set
- **THEN** attempts, concurrency, and context behave exactly as before this change
