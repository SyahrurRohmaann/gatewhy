# Spec Delta — proxy-routing

## Purpose

Penyajian respons non-streaming identik dari cache exact-match.

### ADDED Requirements

#### Requirement: Exact-match response cache

When caching is enabled, the system SHALL key entries by a hash of (path, deployment id, final upstream body), store only successful non-streaming responses for the configured TTL, and serve repeats from cache with `x-cache: HIT` without contacting upstream. Hits SHALL still be recorded in the usage store. Error responses and streaming responses SHALL never be cached.

##### Scenario: Identical repeat served from cache

- **WHEN** the same non-streaming request is sent twice with caching enabled
- **THEN** upstream receives one call, the second response carries `x-cache: HIT` and is identical

##### Scenario: Different request misses

- **WHEN** a request differs from any cached entry
- **THEN** upstream is called and the response carries `x-cache: MISS`

##### Scenario: Errors never cached

- **WHEN** upstream returns an error status
- **THEN** nothing is stored for that key and a repeat request reaches upstream again
