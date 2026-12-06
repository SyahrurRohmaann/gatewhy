# Spec Delta — config

## Purpose

Memperkenalkan skema deployments per alias dengan kompatibilitas
penuh ke config lama (alias lama = satu deployment implisit).

### ADDED Requirements

#### Requirement: Per-alias deployments configuration

The system SHALL accept `[models.deployments]` mapping an alias to a non-empty list of deployments, each with `name`, `base_url`, `upstream_model`, optional `weight` (default 1), optional `provider` label, and optional per-deployment `keys`. An alias without an explicit deployments entry SHALL resolve to exactly one implicit deployment using the global `[upstream]` base_url, the legacy alias target model, and the global key pool.

##### Scenario: Legacy config unchanged

- **WHEN** only `[models.aliases]` and `[[pool.keys]]` are configured
- **THEN** every alias resolves to one implicit deployment and behavior is identical to before this change

##### Scenario: Explicit deployments validated

- **WHEN** a deployments entry is empty, has a duplicate deployment name, an empty base_url or upstream_model, weight 0, or a key with an empty secret or duplicate name within that deployment
- **THEN** the configuration is rejected at load, and on reload the previous configuration remains active
