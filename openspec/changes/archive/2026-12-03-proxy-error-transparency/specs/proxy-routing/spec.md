# proxy-routing

## ADDED Requirements

### Requirement: Surface last upstream error when pool exhausted

The gateway MUST return the last captured upstream error response (status and body) when the pool has no healthy key and the request previously received an upstream 429, 401, 402, or 403.

#### Scenario: Cooldowned key hides upstream 429

- **GIVEN** a single pool key that returns 429 from upstream
- **WHEN** a second request selects no available key
- **THEN** the gateway returns the upstream 429 response with its original body
- **AND** does not return a synthetic 503 no healthy key available

#### Scenario: Truly empty pool still returns 503

- **GIVEN** a pool with no eligible keys and no prior upstream error in the request
- **WHEN** a request selects no available key
- **THEN** the gateway returns 503 no healthy key available

### Requirement: Models list requires gateway key

The GET /v1/models endpoint MUST require the same Authorization Bearer gateway-key header as /v1/chat/completions.

#### Scenario: Unauthenticated models request rejected

- **GIVEN** a gateway without a valid Authorization header
- **WHEN** a GET /v1/models request is made
- **THEN** the gateway returns 401 invalid gateway key

#### Scenario: Authenticated models request succeeds

- **GIVEN** a gateway with a valid Authorization Bearer gateway-key header
- **WHEN** a GET /v1/models request is made
- **THEN** the gateway returns 200 with the configured alias list
