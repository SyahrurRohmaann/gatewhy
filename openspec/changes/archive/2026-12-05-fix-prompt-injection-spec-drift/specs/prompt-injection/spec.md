# Spec Delta — prompt-injection

## Purpose

Mengoreksi requirement injeksi agar cocok dengan perilaku teruji:
prompt operator disisipkan sebagai system message baru di index 0,
bukan di-append ke system message pertama klien.

### MODIFIED Requirements

#### Requirement: Operator prompt inserted at index zero

The system SHALL insert the configured operator system prompt as a new system message at index 0 of the messages array before forwarding the request upstream, ahead of every client message including any client system message.

##### Scenario: Existing system message present

- **WHEN** a request contains a system message followed by a user message
- **THEN** the upstream request carries the operator prompt as `messages[0]` (role `system`) and the client's messages follow unchanged at indices 1..n

##### Scenario: No system message present

- **WHEN** a request's messages contain only a user message
- **THEN** the upstream request has a `system` message at index 0 with exactly the operator prompt, followed by the user message

##### Scenario: Multiple client system messages preserved

- **WHEN** a request contains two system messages
- **THEN** the upstream request carries the operator prompt at index 0 followed by both client system messages unchanged and in order

##### Scenario: Operator prompt empty

- **WHEN** the configured operator prompt is empty or whitespace-only
- **THEN** the request is forwarded unchanged with no modification to any message

### REMOVED Requirements

#### Requirement: Operator prompt merged into system message

**Reason**: Perilaku append tidak pernah diimplementasikan; kode dan test
selalu melakukan insert di index 0. Requirement ini digantikan oleh
"Operator prompt inserted at index zero" di atas.

**Migration**: Tidak ada migrasi kode — rekaman spec mengikuti perilaku
yang sudah teruji.
