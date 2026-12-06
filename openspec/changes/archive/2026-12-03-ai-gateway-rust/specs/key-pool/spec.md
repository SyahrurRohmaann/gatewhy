# Spec Delta

## Purpose

Mengelola kumpulan kunci API LLM dengan bobot: memilih kunci untuk tiap request, melacak kesehatan kunci (cooldown 429, retire 401/403, probe pemulihan), dan menyediakan failover terbatas dalam satu request. Capability ini menjadi tulang punggung ketersediaan gateway saat sebuah kunci di-throttle atau dicabut.

## ADDED Requirements

### Requirement: Weighted-random key selection
The system SHALL select a key from the active pool using weighted-random selection, where each key's probability is proportional to its configured weight.

#### Scenario: Single weighted key
- **WHEN** a request requires a key and the pool has one healthy key with weight 5
- **THEN** the system selects that key and returns it to the caller

#### Scenario: Multiple weighted keys
- **WHEN** the pool has keys A (weight 3) and B (weight 1) and a request requires a key
- **THEN** the system selects a key such that over many selections A is chosen approximately 3× more often than B

#### Scenario: No healthy key
- **WHEN** a request requires a key and every key is on cooldown or retired
- **THEN** the system fails the request with HTTP 503 and a JSON error body

### Requirement: Cooldown on rate limit
The system SHALL place a key on cooldown when an upstream request using it returns HTTP 429, and SHALL exclude the key from selection for an exponential backoff duration starting at 60 seconds and doubling per recurrence up to a 300-second cap.

#### Scenario: First 429
- **WHEN** a key receives an upstream 429 response
- **THEN** the key is excluded from selection for 60 seconds, and the request fails over to the next selected key

#### Scenario: Repeated 429 escalates backoff
- **WHEN** the same key receives a second 429 while already on cooldown
- **THEN** its cooldown extends to 120 seconds, then 240 then 300 seconds on further occurrences

#### Scenario: Success resets backoff
- **WHEN** a key previously on cooldown completes a request successfully
- **THEN** its cooldown is cleared and its backoff level resets to the initial 60 seconds

### Requirement: Long retirement on auth failure
The system SHALL retire a key for 30 minutes when an upstream request using it returns HTTP 401, 402, or 403, and SHALL clear the retirement when the key subsequently succeeds or when configuration is reloaded.

#### Scenario: Auth failure retires key
- **WHEN** a key receives an upstream 401 response
- **THEN** the key is excluded from selection for 30 minutes and the request fails over to the next key

#### Scenario: Retired key succeeds resets
- **WHEN** a retired key is probed or reused after reload and returns a 2xx response
- **THEN** the retirement is cleared and the key rejoins the active pool

#### Scenario: All keys retired
- **WHEN** every key is retired and a request requires a key
- **THEN** the last observed auth error status is surfaced to the client unchanged

### Requirement: Fail-fast on request errors
The system SHALL NOT rotate keys or retry when an upstream request fails with HTTP 400, 404, or 422, and SHALL return the upstream error to the caller directly.

#### Scenario: Invalid request body
- **WHEN** upstream returns 400 to a request
- **THEN** the system returns that 400 to the client without selecting another key

### Requirement: Retry on server errors
The system SHALL retry a request using the same pool up to 2 additional attempts when the upstream returns 5xx or a timeout, without excluding the key, and SHALL return the final error if all attempts fail.

#### Scenario: Transient 5xx
- **WHEN** upstream returns 502 then 200 on retry
- **THEN** the system returns the 200 response to the client

#### Scenario: Persistent 5xx
- **WHEN** upstream returns 500 three times in a row
- **THEN** the system returns the final 500 to the client

### Requirement: Background health probe
The system SHALL run a background task at a configurable interval that re-evaluates keys on cooldown or retirement and returns them to the active pool once their cooldown or retirement duration has elapsed.

#### Scenario: Cooldown expires
- **WHEN** a key's cooldown duration has elapsed
- **THEN** the health probe marks the key eligible for selection again

#### Scenario: Probe interval respected
- **WHEN** a key is on cooldown and the probe interval is 30 seconds
- **THEN** the key is not re-enabled before 30 seconds have passed since its cooldown started
