# Spec Delta — config

## Purpose

Kunci konfigurasi interval heartbeat SSE dengan validasi minimal.

### ADDED Requirements

#### Requirement: Streaming heartbeat configuration

The system SHALL accept `[upstream].stream_heartbeat_secs` with default 15 and SHALL reject a value of 0.

##### Scenario: Default applies

- **WHEN** the key is absent
- **THEN** a 15-second heartbeat interval is used

##### Scenario: Zero rejected

- **WHEN** `stream_heartbeat_secs` is 0
- **THEN** the configuration is rejected at load, and on reload the previous config remains active
