# Spec Delta — config

## Purpose

Artefak operasional (CI/Docker/supply-chain) tidak mengubah perilaku
runtime; dinyatakan di sini agar tidak ada yang mengira ada perubahan
semantik config tersembunyi.

### ADDED Requirements

#### Requirement: Operational artifacts do not change runtime configuration semantics

The system SHALL keep configuration loading, validation, and hot-reload semantics unchanged by this automation change; container and CI artifacts SHALL interact with configuration only by supplying the same TOML file and environment variables the binary already understands.

##### Scenario: Container supplies config by mount and env

- **WHEN** the gateway runs in its container image
- **THEN** it reads the mounted TOML file and resolves `env:VAR` references from the container environment exactly as a local binary does
