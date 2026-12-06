# Spec Delta — proxy-routing

## Purpose

Halaman-halaman konsol statis tambahan atas data Admin API +
metrics yang sudah ada. Tidak ada endpoint data baru.

### ADDED Requirements

#### Requirement: Console sub-pages
The system SHALL serve static console pages at `/pool`, `/model`, `/log`, `/settings`, `/providers`, `/deployments`, `/profiles`, `/semantic`, `/realtime`, and `/share`, each embedded in the binary and rendering live data from the existing `/metrics`, `/healthz`, `/v1/models`, and `/_admin/v1/*` endpoints. Admin write actions from the browser SHALL use a token the operator types in the page (memory of the tab only, never persisted by the gateway).

##### Scenario: Pool page lists client keys
- **WHEN** an operator with an admin token opens `/pool`
- **THEN** client keys are listed from the Admin API without any token or hash values, and create/delete act through the same endpoints

##### Scenario: Pages never invent data
- **WHEN** an upstream endpoint a page depends on is unreachable
- **THEN** the page states that plainly instead of showing placeholder numbers as if live
