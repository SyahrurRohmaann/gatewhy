# Spec Delta — config

## Purpose

Background task pemantau config berhenti bersama proses, bukan
tertinggal setelah server berhenti.

### MODIFIED Requirements

#### Requirement: Hot reload

The system SHALL watch the configuration file and SHALL atomically apply a new configuration when the file changes, without restarting the process or interrupting in-flight requests. The watcher SHALL stop when the process shutdown signal fires.

##### Scenario: Watcher stops with the process

- **WHEN** process shutdown is triggered
- **THEN** config watching ends together with serving, rather than continuing as a detached task
