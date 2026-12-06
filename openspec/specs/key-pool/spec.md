# key-pool Specification

## Purpose

Mengelola kumpulan kunci API LLM dengan bobot: memilih kunci untuk tiap request, melacak kesehatan kunci (cooldown 429, retire 401/403, probe pemulihan), dan menyediakan failover terbatas dalam satu request. Capability ini menjadi tulang punggung ketersediaan gateway saat sebuah kunci di-throttle atau dicabut.

## Requirements

### Requirement: Weighted-random key selection
The system SHALL select a key from the active pool **of the chosen deployment** from among the currently healthy keys (not on cooldown or retired, and with concurrency capacity when configured). Among healthy keys the system SHALL prefer those with the fewest in-flight attempts, breaking ties proportionally to key weight. Deployments that reference a provider profile without their own keys SHALL share that provider's key pool partition, so cooldown, retirement, and concurrency state are shared across all deployments and aliases using the profile. The legacy single-pool configuration SHALL behave exactly as one implicit deployment containing the global pool.

#### Scenario: Busy key skipped for idle healthy key
- **WHEN** one healthy key has attempts in flight and another healthy key is idle
- **THEN** selection picks the idle key

#### Scenario: All idle keys spread by weight
- **WHEN** all healthy keys are idle
- **THEN** selection distributes proportionally to key weight, as before

#### Scenario: Shared provider pool shares cooldown
- **WHEN** two aliases resolve to deployments sharing one provider profile and a key in that pool receives a 429 via one alias
- **THEN** that key is also unavailable to the other alias during its cooldown

#### Scenario: Single weighted key
- **WHEN** a request requires a key and the pool has one healthy key with weight 5
- **THEN** the system selects that key and returns it to the caller

#### Scenario: Multiple weighted keys
- **WHEN** the pool has keys A (weight 3) and B (weight 1) and a request requires a key
- **THEN** the system selects a key such that over many selections A is chosen approximately 3× more often than B

#### Scenario: No healthy key in any deployment
- **WHEN** a request requires a key and every deployment's pool has all keys on cooldown or retired
- **THEN** the system surfaces the last upstream error captured in this request if any, otherwise fails with HTTP 503 and a JSON error body

### Requirement: Cooldown on rate limit
The system SHALL place a key in cooldown after an upstream 429, with duration equal to the maximum of the configured backoff ladder step for the key's current level and any parsed `Retry-After` delta-seconds from the upstream response, capped at `[upstream].max_cooldown_secs`. The ladder level SHALL escalate on repeated 429s regardless of `Retry-After`, and SHALL reset on success.

#### Scenario: First 429
- **WHEN** a key receives an upstream 429 response
- **THEN** the key is excluded from selection for 60 seconds, and the request fails over to the next selected key

#### Scenario: Repeated 429 escalates backoff
- **WHEN** the same key receives a second 429 while already on cooldown
- **THEN** its cooldown extends to 120 seconds, then 240 then 300 seconds on further occurrences

#### Scenario: Success resets backoff
- **WHEN** a key previously on cooldown completes a request successfully
- **THEN** its cooldown is cleared and its backoff level resets to the initial 60 seconds

#### Scenario: Retry-After longer than ladder
- **WHEN** a key at backoff level 0 (ladder 60s) receives 429 with `Retry-After: 300`
- **THEN** the key is unavailable for at least 300 seconds

#### Scenario: Ladder longer than Retry-After
- **WHEN** a key at backoff level 2 (ladder 240s) receives 429 with `Retry-After: 30`
- **THEN** the key is unavailable for at least 240 seconds

#### Scenario: Cap applies
- **WHEN** a key receives 429 with `Retry-After: 86400` and `max_cooldown_secs` is 1800
- **THEN** the cooldown duration does not exceed 1800 seconds

#### Scenario: No usable Retry-After
- **WHEN** a 429 response carries no `Retry-After` header, or a value that is not delta-seconds
- **THEN** the cooldown equals the ladder step for the key's current level, as before

### Requirement: Deployment selection strategies
The system SHALL order eligible deployments by the alias's configured strategy: `weighted` (weighted-random without replacement), `priority` (list order), `round_robin` (rotating start), `least_busy` (fewest currently in-flight attempts first, ties by list order), and `lowest_latency` (lowest EMA of attempt latency first — deployments without samples sort as latency 0 — ties by list order). Eligibility remains health-aware for every strategy (a deployment participates only with an available key and a closed circuit).

#### Scenario: Least-busy avoids the busy deployment
- **WHEN** an alias uses `least_busy` and one eligible deployment has an in-flight attempt while another has none
- **THEN** the idle deployment is attempted first

#### Scenario: Lowest-latency prefers the faster deployment
- **WHEN** an alias uses `lowest_latency` and one eligible deployment's measured latency EMA is lower than another's
- **THEN** the faster deployment is attempted first

#### Scenario: Priority fallback order
- **WHEN** strategy is `priority` and the first deployment exhausts its attempts without success
- **THEN** the next deployment in list order is tried within the same client request

#### Scenario: Round-robin spreads load
- **WHEN** strategy is `round_robin` and two deployments are healthy
- **THEN** consecutive requests start at alternating deployments

#### Scenario: Weighted spreads by weight
- **WHEN** strategy is `weighted` (or default) with deployment weights 3:1
- **THEN** over many requests the heavier deployment is chosen roughly three times as often

#### Scenario: Ineligible deployments skipped
- **WHEN** the first deployment's keys are all on cooldown
- **THEN** it is excluded from the order and the next eligible deployment serves the request

### Requirement: Per-deployment circuit breaker
The system SHALL track consecutive failures per deployment. Upon reaching the configured `failure_threshold` (default 5), the deployment's circuit SHALL open for `open_secs` (default 30) during which the deployment is not eligible for selection. A success SHALL reset the consecutive-failure count and close the circuit. After the open window elapses, the deployment becomes eligible again (half-open); a further failure reopens it for a fresh window.

#### Scenario: Breaker opens after consecutive failures
- **WHEN** a deployment accumulates `failure_threshold` consecutive failures
- **THEN** it is excluded from selection until the open window elapses

#### Scenario: Success resets the count
- **WHEN** a deployment succeeds after some failures below threshold
- **THEN** its consecutive-failure count resets to zero

#### Scenario: Half-open failure reopens
- **WHEN** the open window has elapsed and the next attempt on that deployment fails
- **THEN** the circuit opens again for a fresh window

### Requirement: Per-deployment and per-key concurrency limits
The system SHALL limit simultaneously-started attempts per deployment and per key when `max_concurrency` is configured, by only selecting keys/deployments whose in-flight permit is available. Permits are released when the attempt snapshot is dropped.

#### Scenario: Key at capacity skipped
- **WHEN** a key's in-flight permits are exhausted
- **THEN** selection skips that key (another eligible key serves, or the deployment is ineligible)

#### Scenario: Deployment at capacity skipped
- **WHEN** a deployment's in-flight permits are exhausted
- **THEN** the deployment is not eligible and the next deployment serves the request

#### Scenario: Permit release on completion
- **WHEN** an attempt finishes (success, failure, or snapshot dropped)
- **THEN** its permits return to the pool for subsequent selections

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
