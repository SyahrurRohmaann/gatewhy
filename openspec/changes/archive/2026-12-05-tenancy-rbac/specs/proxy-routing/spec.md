# Spec Delta — proxy-routing

## Purpose

Peran menegakkan akses Admin API: mutasi untuk master/admin, baca umum
untuk member, baca usage/pricing untuk viewer.

### MODIFIED Requirements

#### Requirement: Admin API role enforcement

The system SHALL gate `/_admin/v1/*` by identity role: mutations (POST/DELETE/PATCH) require master or `admin`; general reads require master, `admin`, or `member`; usage and pricing reads additionally allow `viewer`. Unauthenticated requests SHALL receive 401 and insufficient-role requests 403, with no state changes.

##### Scenario: Admin role mutates

- **WHEN** a client key with role `admin` creates another client key
- **THEN** the creation succeeds as it would for the master key

##### Scenario: Member cannot mutate

- **WHEN** a client key with role `member` attempts a mutation endpoint
- **THEN** the system returns 403 and nothing changes

##### Scenario: Viewer is read-limited

- **WHEN** a client key with role `viewer` lists client keys or mutates
- **THEN** the system returns 403, while usage reads remain available
