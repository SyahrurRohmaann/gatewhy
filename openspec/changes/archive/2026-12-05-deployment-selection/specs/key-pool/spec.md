# Spec Delta — key-pool

## Purpose

Urutan percobaan deployment ditentukan strategi per alias, hanya
atas deployment yang eligible (punya key available).

### ADDED Requirements

#### Requirement: Deployment selection strategies

The system SHALL order an alias's eligible deployments for a request by its configured strategy: weighted-random proportional to deployment weight, round-robin rotation, or list priority (fallback chain). Only deployments with an available key are eligible. `least_busy` and `lowest_latency` SHALL behave as `weighted` until real in-flight/latency metrics exist (stated limitation).

##### Scenario: Priority fallback order

- **WHEN** strategy is `priority` and the first deployment exhausts its attempts without success
- **THEN** the next deployment in list order is tried within the same client request

##### Scenario: Round-robin spreads load

- **WHEN** strategy is `round_robin` and two deployments are healthy
- **THEN** consecutive requests start at alternating deployments

##### Scenario: Weighted spreads by weight

- **WHEN** strategy is `weighted` (or default) with deployment weights 3:1
- **THEN** over many requests the heavier deployment is chosen roughly three times as often

##### Scenario: Ineligible deployments skipped

- **WHEN** the first deployment's keys are all on cooldown
- **THEN** it is excluded from the order and the next eligible deployment serves the request
