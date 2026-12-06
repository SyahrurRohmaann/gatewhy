# Spec Delta — proxy-routing

## Purpose

Route konsol web statis di `/` dengan data hidup dari endpoint
observabilitas yang sudah ada.

### ADDED Requirements

#### Requirement: Web console at root
The system SHALL serve an HTML console page at `GET /` (embedded in the binary) that renders live pool state from the existing `/metrics` exposition and liveness from `/healthz`, refreshing periodically and indicating unreachability honestly when fetches fail.

##### Scenario: Console loads with live data
- **WHEN** an operator opens `/` on a running gateway that has healthy pool keys
- **THEN** the page shows the gateway-ok strip, one row per pool key with its state, and per-alias request counts from the metrics exposition

##### Scenario: Gateway unreachable is stated
- **WHEN** the metrics/health fetches fail
- **THEN** the status strip reads unreachable instead of showing stale numbers as if live
