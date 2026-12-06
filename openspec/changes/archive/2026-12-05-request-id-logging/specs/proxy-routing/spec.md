# Spec Delta — proxy-routing

## Purpose

Setiap request memiliki satu request ID yang sama di respons klien,
panggilan upstream, dan record log — diterima dari klien bila valid,
digenerate bila tidak.

### ADDED Requirements

#### Requirement: Request ID propagation

The system SHALL derive a request ID for every request: the client's `X-Request-Id` header value when it is 1–128 bytes of ASCII printable non-space characters, otherwise a generated `req_<32 lowercase hex>` value. The same ID SHALL be sent to upstream as `X-Request-Id`, returned to the client as `X-Request-Id` (unless the forwarded upstream response already carries its own), and recorded as the `request_id` field of the request's tracing span and usage records.

##### Scenario: No client header

- **WHEN** a request arrives without `X-Request-Id`
- **THEN** the gateway generates an ID, the upstream receives that ID in `X-Request-Id`, and the client response carries the same ID

##### Scenario: Valid client header honored

- **WHEN** a request arrives with `X-Request-Id: client-abc`
- **THEN** upstream and the client response both carry `client-abc`

##### Scenario: Invalid client header replaced

- **WHEN** a request arrives with an `X-Request-Id` that is empty, longer than 128 bytes, or contains spaces/non-ASCII
- **THEN** the gateway uses a generated ID instead, and the invalid value is never forwarded upstream

##### Scenario: Upstream response ID preserved

- **WHEN** an upstream error response being passed through carries its own `x-request-id`
- **THEN** the client receives the upstream value (existing passthrough behavior), while gateway logs still record the gateway request ID
