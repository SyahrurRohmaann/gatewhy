# Spec Delta

## Purpose

Memuat dan memvalidasi konfigurasi runtime gateway — kumpulan kunci, bobot, upstream, prompt tambahan, kunci otentikasi, dan interval probe — dari file TOML, termasuk reload hangat dan penolakan konfigurasi rusak tanpa mengganggu proses berjalan.

## ADDED Requirements

### Requirement: TOML configuration load
The system SHALL load configuration from a TOML file at startup, and SHALL fail to start with a clear error message when the file is missing or invalid.

#### Scenario: Valid config at startup
- **WHEN** the gateway starts with a well-formed TOML config
- **THEN** the gateway binds its listener and begins serving

#### Scenario: Invalid config at startup
- **WHEN** the gateway starts with a malformed TOML file
- **THEN** the gateway exits with a non-zero code and an error message naming the offending field

### Requirement: Configuration validation
The system SHALL reject a configuration containing at least one of the following at load or reload time: a key pool with zero keys, a gateway key that is empty, or a malformed alias mapping.

#### Scenario: Empty key pool
- **WHEN** the pool section declares no keys
- **THEN** the configuration is rejected at startup

#### Scenario: Empty gateway key
- **WHEN** the gateway key is empty or whitespace
- **THEN** the configuration is rejected at startup

### Requirement: Hot reload
The system SHALL watch the configuration file and SHALL atomically apply a new configuration when the file changes, without restarting the process or interrupting in-flight requests.

#### Scenario: Config file changed
- **WHEN** the config file is edited and saved
- **THEN** subsequent requests observe the new pool, prompt, aliases, and gateway key without a restart

#### Scenario: Malformed reload keeps old config
- **WHEN** the config file is saved with invalid content
- **THEN** the previous valid configuration continues to serve and the system logs the reload error

### Requirement: Runtime state reset on reload
The system SHALL reset per-key retirement state on configuration reload, so retired keys are re-evaluated against the new configuration.

#### Scenario: Reload clears retirement
- **WHEN** a key is retired and the config is reloaded
- **THEN** the key becomes eligible for selection again, subject to the new configuration

### Requirement: Operator prompt configuration
The system SHALL read the operator system prompt and the per-model injection flag from configuration, and SHALL distinguish an explicitly empty prompt from an absent one.

#### Scenario: Prompt present
- **WHEN** the config defines a non-empty `system_prompt`
- **THEN** the prompt is merged into flagged models' requests as specified by the prompt-injection capability

#### Scenario: Prompt absent or empty
- **WHEN** the config omits the prompt or sets it empty
- **THEN** injection is disabled and requests are forwarded unchanged
