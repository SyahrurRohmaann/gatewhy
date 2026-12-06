# Spec Delta — config

## Purpose

Knob semantic cache per alias, opsional dan mati secara default.

### MODIFIED Requirements

#### Requirement: Provider, model, and alias profiles
The system SHALL accept `[providers.<name>]` (shared `base_url`, dialect `provider`, key pool and dialect fields), `[models.profiles.<name>]` (`provider` naming a provider profile, `upstream_model`, `context_window_tokens`, `max_output_tokens`), and `[models.alias_profiles.<alias>]` (`model_profile` plus per-alias overrides: injection flag and system prompt, client allowlist, sampling parameter defaults/maximums, streaming/tools switches, auto-compact settings, and semantic-cache settings). A deployment MAY reference `provider_profile` and/or `model_profile`; fields set directly on the deployment win over profile values. Unknown profile references, duplicate profile/key names, zero values in set context knobs, empty client allowlists, `keep_recent_turns` of 0, a semantic similarity outside (0, 1], and a semantic TTL of 0 SHALL be rejected at load. Legacy `[models.aliases]` and `[models.deployments]` forms SHALL keep their exact previous meaning.

##### Scenario: Same model exposed as two aliases from one profile
- **WHEN** two alias profiles point at the same model profile
- **THEN** both aliases resolve to deployments with that profile's upstream model and defaults

##### Scenario: Deployment field wins over profile
- **WHEN** a deployment sets `base_url` directly while referencing a provider profile
- **THEN** the deployment's own `base_url` is used for that deployment

##### Scenario: Unknown profile reference rejected
- **WHEN** a model profile names a provider profile that is not defined
- **THEN** the config is rejected at load and the previous config stays active

##### Scenario: Empty client allowlist rejected
- **WHEN** an alias profile sets `allowed_client_names` to an empty list
- **THEN** the configuration is rejected at load

##### Scenario: Invalid semantic similarity rejected
- **WHEN** an alias profile sets `semantic_similarity` above 1.0
- **THEN** the configuration is rejected at load
