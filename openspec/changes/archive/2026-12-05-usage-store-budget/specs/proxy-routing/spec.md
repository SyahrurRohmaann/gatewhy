# Spec Delta — proxy-routing

## Purpose

Biaya dicatat per request dan budget ditegakkan sebelum upstream.

### ADDED Requirements

#### Requirement: Usage store recording

The system SHALL record each completed request's token usage and computed cost into an aggregated usage store keyed by (client identity, alias, upstream model), retaining the most recent events in a bounded ring.

##### Scenario: Cost aggregated per identity and model

- **WHEN** a priced model completes a request with usage
- **THEN** the store aggregates its tokens and micro-USD cost under that identity and model

#### Requirement: Budget enforcement

The system SHALL reject a request with HTTP 429 `budget_exceeded` before contacting upstream when the authenticated identity's accumulated cost has reached its configured `budget_usd_micro`, including `x-budget-limit-micro-usd` and `x-budget-remaining-micro-usd` headers.

##### Scenario: Budget exhausted

- **WHEN** an identity's accumulated cost meets or exceeds its budget
- **THEN** further requests receive 429 `budget_exceeded` and upstream receives nothing
