# Spec Delta — config

## Purpose

Kredensial klien per-key disimpan sebagai hash atau referensi env,
tidak pernah plaintext yang perlu tertulis.

### ADDED Requirements

#### Requirement: Per-client keys in configuration

The system SHALL accept `[[auth.client_keys]]` entries with a unique non-empty `name`, exactly one credential source (`key_hash` as SHA-256 hex, or `key_env` as an `env:VAR` reference resolved at load), optional `allowed_models`, and optional `expires_at` (unix seconds). Entries violating these rules SHALL be rejected at load, keeping the previous config on reload.

##### Scenario: Valid client key accepted

- **WHEN** an entry has a name, one credential source, and valid optional fields
- **THEN** the configuration loads and the key is usable

##### Scenario: Ambiguous credential rejected

- **WHEN** an entry sets both or neither of key_hash/key_env
- **THEN** the configuration is rejected
