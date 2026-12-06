# Spec Delta — proxy-routing

## Purpose

Guardrail per-alias (akses/parameter/switch perilaku) dan
auto-compact deterministik sebelum penolakan konteks.

### ADDED Requirements

#### Requirement: Per-alias client allowlist
The system SHALL, when an alias profile sets `allowed_client_names`, reject chat requests from identities not in the list with 403 `model_not_allowed` before any upstream contact, in addition to the existing per-client model allowlist (both must pass).

##### Scenario: Unlisted client rejected
- **WHEN** a client whose identity is not in the alias's allowlist posts to that alias
- **THEN** the system returns 403 and upstream receives nothing

#### Requirement: Per-alias behavior switches and parameter bounds
The system SHALL reject chat requests violating the alias profile's switches with 400 before upstream contact: `stream: true` when `allow_streaming = false` (`streaming_disabled`), a non-empty `tools` array when `allow_tools = false` (`tools_disabled`), and sampling values above configured maximums (`parameter_out_of_range`). When the client omits a sampling parameter that has a configured default, the system SHALL set the default on the upstream body.

##### Scenario: Streaming disabled for alias
- **WHEN** a client posts `stream: true` to an alias with `allow_streaming = false`
- **THEN** the system returns 400 `streaming_disabled` and upstream receives nothing

##### Scenario: Parameter above maximum
- **WHEN** a client sends `temperature` above the alias maximum
- **THEN** the system returns 400 `parameter_out_of_range` and upstream receives nothing

##### Scenario: Default applied when omitted
- **WHEN** a client omits `temperature` and the alias profile configures a default
- **THEN** the upstream body carries the configured default

#### Requirement: Effective context limit and auto-compact
The effective context limit for a deployment SHALL be the minimum of the context knobs set anywhere in its resolution chain (`max_context_tokens`, deployment/alias/model `context_window_tokens`). For chat completions, when the alias enables `auto_compact` and the estimated size exceeds the limit, the system SHALL first compact deterministically — keeping contiguous system/developer messages, the first non-system message, and the most recent `keep_recent_turns` blocks (an assistant message carrying `tool_calls` plus its following tool results is one indivisible block) — and only reject with 413 `context_too_large` if the compacted body still exceeds the limit.

##### Scenario: Compaction avoids rejection
- **WHEN** a long chat history exceeds the limit and auto-compact is enabled for the alias
- **THEN** upstream receives the compacted body (system, first user turn, and recent turns preserved; middle turns dropped)

##### Scenario: Still too large after compaction
- **WHEN** the body still exceeds the limit after compaction (or compaction is disabled)
- **THEN** the system returns 413 `context_too_large` before upstream contact, as before
