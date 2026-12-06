# Spec Delta — key-pool

## Purpose

Pool key kini milik per-deployment dengan satu deployment implisit
global yang selalu ada, menjaga perilaku lama untuk config lama.

### MODIFIED Requirements

#### Requirement: Weighted-random key selection
The system SHALL select a key from the active pool **of the chosen deployment** using weighted-random selection, where each key's probability is proportional to its configured weight. The legacy single-pool configuration SHALL behave exactly as one implicit deployment containing the global pool.

##### Scenario: Single weighted key
- **WHEN** a request requires a key and the chosen deployment's pool has one healthy key with weight 5
- **THEN** the system selects that key and returns it to the caller

##### Scenario: No healthy key in any deployment
- **WHEN** a request requires a key and every deployment's pool has all keys on cooldown or retired
- **THEN** the system surfaces the last upstream error captured in this request if any, otherwise fails with HTTP 503 and a JSON error body
