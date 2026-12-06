# Spec Delta — proxy-routing

## Purpose

Steps per deployment dan penolakan context berlebih sebelum upstream.

### ADDED Requirements

#### Requirement: Per-deployment attempt budget

The system SHALL cap attempts within one deployment per client request at that deployment's `max_attempts` when set (minimum 1), otherwise at `1 + [upstream].max_retries`. Exhausting a deployment's budget SHALL move to the next deployment in the attempt order.

##### Scenario: Deployment attempt budget honored

- **WHEN** a deployment sets `max_attempts = 1` and its upstream keeps failing retryably
- **THEN** exactly one attempt is made against that deployment for the request before moving on

#### Requirement: Context size guard

The system SHALL estimate request tokens as ceil(json_chars / 4) of the final upstream body and, when a deployment's `max_context_tokens` is set and exceeded, reject with HTTP 413 `context_too_large` before contacting that deployment's upstream.

##### Scenario: Oversized context for deployment rejected

- **WHEN** a request targets a deployment whose `max_context_tokens` is below the estimated size
- **THEN** the system returns 413 with `error.code` = `context_too_large` and upstream receives nothing
