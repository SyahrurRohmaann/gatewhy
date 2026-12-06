# Spec Delta — proxy-routing

## Purpose

Record usage diteruskan ke exporter webhook latar tanpa pernah
memperlambat atau menggagalkan jalur request.

### ADDED Requirements

#### Requirement: Generic webhook usage exporter

When `[telemetry].webhook_url` is configured, the system SHALL enqueue one JSON event per completed usage record (names and numbers only — never bodies or secrets) to a bounded background queue and POST them to the configured URL with the configured timeout. Enqueueing SHALL never block or fail the request path; when the queue is full, events SHALL be dropped and counted.

##### Scenario: Event delivered to webhook

- **WHEN** a request completes with usage recorded and a webhook URL is configured
- **THEN** the webhook endpoint receives one JSON POST describing that completion

##### Scenario: Exporter disabled by default

- **WHEN** no webhook URL is configured
- **THEN** no network traffic is generated and request behavior is unchanged
