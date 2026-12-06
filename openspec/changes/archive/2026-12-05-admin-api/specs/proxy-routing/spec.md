# Spec Delta — proxy-routing

## Purpose

Namespace administrasi terproteksi master key untuk mengelola client
key dan pricing lewat jalur swap yang sama dengan hot reload.

### ADDED Requirements

#### Requirement: Admin API master-only protection

The system SHALL expose `/_admin/v1/*` endpoints requiring the master gateway key: unauthenticated requests SHALL receive 401, and authenticated non-master identities SHALL receive 403.

##### Scenario: Client key forbidden from admin

- **WHEN** a client key calls any `/_admin/v1/*` endpoint
- **THEN** the system returns 403 and no state changes

#### Requirement: Client key administration

The system SHALL create client keys via `POST /_admin/v1/client-keys` returning the token exactly once (`token_once`) while storing only its SHA-256 hash, list keys without secrets, and revoke keys via `DELETE /_admin/v1/client-keys/{name}` after which the token no longer authenticates. All mutations SHALL go through the validated config swap, so a rejected mutation leaves the previous configuration fully active.

##### Scenario: Create then use then revoke

- **WHEN** an operator creates a client key, uses its token once, then deletes it
- **THEN** the token works between creation and deletion and returns 401 afterwards

##### Scenario: Duplicate name rejected

- **WHEN** creating a client key whose name already exists
- **THEN** the system responds 409 and the existing key is unchanged

#### Requirement: Admin audit log

The system SHALL record each admin mutation attempt by the master identity (action, target, timestamp, request_id when present) into a bounded in-memory audit ring readable via `GET /_admin/v1/audit`.

##### Scenario: Mutation audited

- **WHEN** a client key is created through the Admin API
- **THEN** the audit log contains an entry naming the action and target
