# Spec Delta — key-pool

## Purpose

Memastikan cooldown 429 tidak pernah lebih pendek dari waktu tunggu yang
diminta upstream lewat `Retry-After`, dan tidak pernah melebihi
langit-langit operator.

### MODIFIED Requirements

#### Requirement: Cooldown after rate limiting

The system SHALL place a key in cooldown after an upstream 429, with duration equal to the maximum of the configured backoff ladder step for the key's current level and any parsed `Retry-After` delta-seconds from the upstream response, capped at `[upstream].max_cooldown_secs`. The ladder level SHALL escalate on repeated 429s regardless of `Retry-After`, and SHALL reset on success.

##### Scenario: Retry-After longer than ladder

- **WHEN** a key at backoff level 0 (ladder 60s) receives 429 with `Retry-After: 300`
- **THEN** the key is unavailable for at least 300 seconds

##### Scenario: Ladder longer than Retry-After

- **WHEN** a key at backoff level 2 (ladder 240s) receives 429 with `Retry-After: 30`
- **THEN** the key is unavailable for at least 240 seconds

##### Scenario: Cap applies

- **WHEN** a key receives 429 with `Retry-After: 86400` and `max_cooldown_secs` is 1800
- **THEN** the cooldown duration does not exceed 1800 seconds

##### Scenario: No usable Retry-After

- **WHEN** a 429 response carries no `Retry-After` header, or a value that is not delta-seconds
- **THEN** the cooldown equals the ladder step for the key's current level, as before

##### Scenario: Escalation and reset unchanged

- **WHEN** a key receives repeated 429s
- **THEN** its ladder level escalates 60s → 120s → 240s → 300s (capped), and a subsequent success resets the level to 0
