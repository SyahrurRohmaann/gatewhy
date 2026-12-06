# Spec Delta — key-pool

## Purpose

Pool key provider bersama (satu akun/base_url, banyak key) dan
pemilihan key yang menghindari key sibuk di antara yang sehat.

### MODIFIED Requirements

#### Requirement: Weighted-random key selection
The system SHALL select a key from the active pool **of the chosen deployment** from among the currently healthy keys (not on cooldown or retired, and with concurrency capacity when configured). Among healthy keys the system SHALL prefer those with the fewest in-flight attempts, breaking ties proportionally to key weight. Deployments that reference a provider profile without their own keys SHALL share that provider's key pool partition, so cooldown, retirement, and concurrency state are shared across all deployments and aliases using the profile. The legacy single-pool configuration SHALL behave exactly as one implicit deployment containing the global pool.

##### Scenario: Busy key skipped for idle healthy key
- **WHEN** one healthy key has attempts in flight and another healthy key is idle
- **THEN** selection picks the idle key

##### Scenario: All idle keys spread by weight
- **WHEN** all healthy keys are idle
- **THEN** selection distributes proportionally to key weight, as before

##### Scenario: Shared provider pool shares cooldown
- **WHEN** two aliases resolve to deployments sharing one provider profile and a key in that pool receives a 429 via one alias
- **THEN** that key is also unavailable to the other alias during its cooldown
