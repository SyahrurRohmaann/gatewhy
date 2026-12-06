# Spec Delta — key-pool

## Purpose

Strategi `least_busy` dan `lowest_latency` memilih berdasarkan
metrik nyata per deployment (in-flight dan EMA latensi), bukan
lagi berperilaku seperti `weighted`.

### MODIFIED Requirements

#### Requirement: Deployment selection strategies
The system SHALL order eligible deployments by the alias's configured strategy: `weighted` (weighted-random without replacement), `priority` (list order), `round_robin` (rotating start), `least_busy` (fewest currently in-flight attempts first, ties by list order), and `lowest_latency` (lowest EMA of attempt latency first — deployments without samples sort as latency 0 — ties by list order). Eligibility remains health-aware for every strategy (a deployment participates only with an available key and a closed circuit).

##### Scenario: Least-busy avoids the busy deployment
- **WHEN** an alias uses `least_busy` and one eligible deployment has an in-flight attempt while another has none
- **THEN** the idle deployment is attempted first

##### Scenario: Lowest-latency prefers the faster deployment
- **WHEN** an alias uses `lowest_latency` and one eligible deployment's measured latency EMA is lower than another's
- **THEN** the faster deployment is attempted first
