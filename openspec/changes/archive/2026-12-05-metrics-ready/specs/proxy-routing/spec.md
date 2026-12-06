# Spec Delta — proxy-routing

## Purpose

Endpoint observability: metrics Prometheus dan readiness berbasis pool.

### ADDED Requirements

#### Requirement: Prometheus metrics endpoint

The system SHALL expose `GET /metrics` returning Prometheus text format with usage counters/cost from the usage store and pool state gauges, without requiring authentication (local scraper trust model, same as `/healthz`).

##### Scenario: Metrics after traffic

- **WHEN** a request has completed successfully
- **THEN** `/metrics` contains the corresponding `gatewhy_requests_total` series with value at least 1

#### Requirement: Readiness endpoint

The system SHALL expose `GET /ready` returning HTTP 200 only when at least one configured deployment has an available key, and HTTP 503 otherwise. `/ready` SHALL differ semantically from `/healthz` (liveness): readiness means able to serve now.

##### Scenario: Ready when a key is available

- **WHEN** at least one deployment has an available key
- **THEN** `/ready` returns 200

##### Scenario: Not ready when all keys restricted

- **WHEN** every configured deployment's keys are on cooldown or retired (or no alias is configured)
- **THEN** `/ready` returns 503 while `/healthz` still returns 200
