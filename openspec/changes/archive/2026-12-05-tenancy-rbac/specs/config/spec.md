# Spec Delta — config

## Purpose

Label tenancy opsional per client key: org, team, role.

### ADDED Requirements

#### Requirement: Per-client tenancy labels

The system SHALL accept optional `org`, `team`, and `role` (`admin` | `member` | `viewer`, default `member`) per client key, rejecting unknown role values at load (previous config remains on reload). The master gateway key acts as role `master` above all.

##### Scenario: Unknown role rejected
- **WHEN** a client key sets a role outside the known set
- **THEN** the configuration is rejected

##### Scenario: Defaults preserve behavior
- **WHEN** org/team/role are absent
- **THEN** the identity behaves as a plain member key, exactly as before
