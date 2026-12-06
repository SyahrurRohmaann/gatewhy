# Spec Delta — config

## Purpose

IP allowlist per client key sebagai konfigurasi eksplisit.

### ADDED Requirements

#### Requirement: Per-client IP allowlist configuration

The system SHALL accept optional `allowed_ips` (list of IPs or CIDRs, v4/v6) per client key, rejecting unparsable entries at load (previous config remains on reload). Absent means any source address is accepted, as before.

##### Scenario: Invalid CIDR rejected
- **WHEN** an `allowed_ips` entry cannot be parsed as IP or CIDR
- **THEN** the configuration is rejected

##### Scenario: Absent means unrestricted
- **WHEN** a client key has no `allowed_ips`
- **THEN** requests from any source address are accepted as before
