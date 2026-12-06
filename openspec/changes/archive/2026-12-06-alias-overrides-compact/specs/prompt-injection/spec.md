# Spec Delta — prompt-injection

## Purpose

Keputusan dan teks injeksi dapat ditimpa per alias; tabel lama
tetap menjadi default.

### MODIFIED Requirements

#### Requirement: Operator prompt injection scope
The system SHALL insert the operator system prompt at index 0 of the client `messages` array only for deployments resolved from aliases flagged for injection. Flag resolution order SHALL be: the alias profile's `inject` when set, otherwise the legacy `[prompt.inject]` table keyed by alias/upstream-model. When injection is active for a deployment whose alias profile sets `system_prompt`, that alias-specific prompt SHALL be inserted instead of the global `[prompt].system_prompt`. Contiguous system/developer messages from the operator and from the client are not merged; the operator prompt is always its own message at index 0.

##### Scenario: Alias flag disables legacy injection
- **WHEN** the legacy table flags an alias's upstream model but the alias profile sets `inject = false`
- **THEN** no operator message is inserted for that alias's deployments

##### Scenario: Alias flag enables injection with its own prompt
- **WHEN** an alias profile sets `inject = true` and `system_prompt`
- **THEN** that prompt is inserted at index 0 for that alias's deployments, even if the legacy table does not flag the model

##### Scenario: Legacy behavior without alias profile
- **WHEN** an alias has no alias profile injection settings
- **THEN** injection follows the legacy table and the global operator prompt exactly as before
