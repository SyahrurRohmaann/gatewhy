# config

## ADDED Requirements

### Requirement: Optional upstream proxy

The gateway MUST support an optional [upstream].proxy section with url (http/https/socks5) plus optional username and password for HTTP basic auth.

#### Scenario: Proxy configured routes all upstream traffic

- **GIVEN** a config with proxy set
- **WHEN** the gateway forwards an upstream request
- **THEN** the request routes through the configured proxy

#### Scenario: No proxy configured connects directly

- **GIVEN** a config without proxy
- **WHEN** the gateway forwards an upstream request
- **THEN** the request connects directly to the upstream
