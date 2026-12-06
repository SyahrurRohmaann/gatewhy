# Spec Delta — key-pool

## Purpose

Concurrency in-flight dibatasi per deployment dan per key; slot yang
penuh membuat pemiliknya tidak eligible (fallback normal), bukan antre.

### ADDED Requirements

#### Requirement: Per-deployment and per-key concurrency limits

The system SHALL limit simultaneously-started attempts per deployment and per key when `max_concurrency` is configured, by only selecting keys/deployments whose in-flight permit is available. Permits are released when the attempt snapshot is dropped.

##### Scenario: Key at capacity skipped

- **WHEN** a key's in-flight permits are exhausted
- **THEN** selection skips that key (another eligible key serves, or the deployment is ineligible)

##### Scenario: Deployment at capacity skipped

- **WHEN** a deployment's in-flight permits are exhausted
- **THEN** the deployment is not eligible and the next deployment serves the request

##### Scenario: Permit release on completion

- **WHEN** an attempt finishes (success, failure, or snapshot dropped)
- **THEN** its permits return to the pool for subsequent selections
