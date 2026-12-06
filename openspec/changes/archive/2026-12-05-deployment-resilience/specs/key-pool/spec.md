# Spec Delta — key-pool

## Purpose

Circuit breaker per deployment: kegagalan beruntun membuka sirkuit
sementara agar deployment yang sakit tidak terus dicoba.

### ADDED Requirements

#### Requirement: Per-deployment circuit breaker

The system SHALL track consecutive failures per deployment. Upon reaching the configured `failure_threshold` (default 5), the deployment's circuit SHALL open for `open_secs` (default 30) during which the deployment is not eligible for selection. A success SHALL reset the consecutive-failure count and close the circuit. After the open window elapses, the deployment becomes eligible again (half-open); a further failure reopens it for a fresh window.

##### Scenario: Breaker opens after consecutive failures

- **WHEN** a deployment accumulates `failure_threshold` consecutive failures
- **THEN** it is excluded from selection until the open window elapses

##### Scenario: Success resets the count

- **WHEN** a deployment succeeds after some failures below threshold
- **THEN** its consecutive-failure count resets to zero

##### Scenario: Half-open failure reopens

- **WHEN** the open window has elapsed and the next attempt on that deployment fails
- **THEN** the circuit opens again for a fresh window
