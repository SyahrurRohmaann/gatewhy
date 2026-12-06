# Spec Delta — proxy-routing

## Purpose

Memastikan terminasi proses tidak memutus stream yang sedang berjalan:
server berhenti menerima koneksi baru, menyelesaikan yang aktif, lalu
berhenti.

### ADDED Requirements

#### Requirement: Graceful drain on shutdown signal

The system SHALL, upon a termination signal (SIGINT, and SIGTERM where supported), stop accepting new connections and allow in-flight requests and streams to complete before the process exits.

##### Scenario: Active stream finishes during drain

- **WHEN** shutdown is triggered while a streaming response is in progress
- **THEN** the in-flight stream continues to its normal completion (including `[DONE]`) and only then does serving end

##### Scenario: No new connections after drain begins

- **WHEN** shutdown has been triggered
- **THEN** new connection attempts are refused instead of being served
