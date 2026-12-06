# Spec Delta — proxy-routing

## Purpose

Penegakan allowlist IP dari alamat koneksi nyata dan security headers
pada semua respons gateway.

### ADDED Requirements

#### Requirement: IP allowlist enforcement

The system SHALL enforce a client identity's `allowed_ips` (when set) against the TCP connection's source address — never forwarded headers — returning 403 `ip_not_allowed` without contacting upstream on mismatch, and failing closed when the source address is unavailable.

##### Scenario: Disallowed source rejected
- **WHEN** a client key with `allowed_ips` is used from an address outside the list
- **THEN** the system returns 403 with `error.code` = `ip_not_allowed` and upstream receives nothing

##### Scenario: Allowed source passes
- **WHEN** the source address matches an allowlist entry
- **THEN** the request proceeds normally after authentication

#### Requirement: Security response headers

The system SHALL set `x-content-type-options: nosniff`, `cache-control: no-store`, and `referrer-policy: no-referrer` on gateway-produced responses (including its errors), without overwriting values already set by the upstream passthrough path.

##### Scenario: Headers present on success and error

- **WHEN** any gateway-handled request completes (success relay or gateway error)
- **THEN** the three security headers are present on the response
