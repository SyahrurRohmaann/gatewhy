# Spec Delta — proxy-routing

## Purpose

Penegakan limit laju per identitas sebelum upstream, dengan header
standar agar klien dapat beradaptasi.

### ADDED Requirements

#### Requirement: Per-client rate limiting enforcement

The system SHALL enforce the authenticated identity's configured RPM (token bucket per minute), TPM (deducted from actual recorded usage), and concurrent-attempt limits before contacting upstream. Violations SHALL return HTTP 429 with `error.code` = `rate_limit_exceeded`, a `Retry-After` header, and SHALL NOT contact upstream. Responses for limited identities SHALL carry `x-ratelimit-limit-*` and `x-ratelimit-remaining-*` headers.

##### Scenario: RPM limit trips

- **WHEN** an identity exceeds its requests-per-minute budget
- **THEN** further requests receive 429 with rate-limit headers until the bucket refills

##### Scenario: Concurrent limit trips

- **WHEN** an identity already has its maximum concurrent attempts in flight
- **THEN** the next request receives 429 instead of starting another attempt

##### Scenario: Unlimited identity unaffected

- **WHEN** an identity has no configured limits
- **THEN** requests proceed exactly as before this change
