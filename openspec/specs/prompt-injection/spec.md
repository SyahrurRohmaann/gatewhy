# prompt-injection Specification

## Purpose

Menjamin prompt tambahan milik operator hadir sebagai system message di index 0
pada setiap request chat yang masuk dalam scope injeksi, dengan aturan scope
per-alias yang ketat. Capability ini memastikan instruksi operasional operator
tidak dapat dilewati klien dan tidak pernah bocor ke model yang tidak ditandai.

> Koreksi drift (2026-12-05 docs pass): requirement lama spec ini menyatakan
> prompt di-*append* ke system message pertama klien. Kode (`prompt.rs`
> `merge_prompt`) dan test-nya melakukan **insert di index 0** — prompt
> operator selalu menjadi system message pertama, pesan klien utuh di
> belakangnya. Spec di bawah ini ditulis ulang mengikuti perilaku teruji
> tersebut. Lihat `docs/05-prompt-injection.md`.

## Requirements

### Requirement: Operator prompt inserted at index zero

The system SHALL insert the configured operator system prompt as a new system message at index 0 of the messages array before forwarding the request upstream, ahead of every client message including any client system message.

#### Scenario: Existing system message present

- **WHEN** a request contains a system message followed by a user message
- **THEN** the upstream request carries the operator prompt as `messages[0]` (role `system`) and the client's messages follow unchanged at indices 1..n

#### Scenario: No system message present

- **WHEN** a request's messages contain only a user message
- **THEN** the upstream request has a `system` message at index 0 with exactly the operator prompt, followed by the user message

#### Scenario: Multiple client system messages preserved

- **WHEN** a request contains two system messages
- **THEN** the upstream request carries the operator prompt at index 0 followed by both client system messages unchanged and in order

#### Scenario: Operator prompt empty

- **WHEN** the configured operator prompt is empty or whitespace-only
- **THEN** the request is forwarded unchanged with no modification to any message

### Requirement: Injection scoped by model alias

The system SHALL apply prompt injection only when the request's resolved upstream model is reachable from at least one alias flagged `true` in `[prompt.inject]`, and SHALL forward all other models without modification. Since alias-overrides-compact (7b), an alias profile's `inject` flag — when set — overrides the legacy table for that alias, and its `system_prompt` — when set and non-empty — replaces the global operator prompt for that alias's deployments.

#### Scenario: Model flagged for injection

- **WHEN** a request uses model alias "vip-model" which is configured with injection enabled
- **THEN** the operator prompt is inserted at index 0 into the upstream messages

#### Scenario: Model not flagged

- **WHEN** a request uses a model that is not configured for injection
- **THEN** the request is forwarded with messages unchanged

#### Scenario: Shared upstream model flagged via another alias

- **WHEN** two aliases map to the same upstream model and only one alias is flagged for injection
- **THEN** requests using either alias receive the injection, because flag matching is performed against the resolved upstream model name

#### Scenario: Alias flag disables legacy injection
- **WHEN** the legacy table flags an alias's upstream model but the alias profile sets `inject = false`
- **THEN** no operator message is inserted for that alias's deployments

#### Scenario: Alias flag enables injection with its own prompt
- **WHEN** an alias profile sets `inject = true` and `system_prompt`
- **THEN** that prompt is inserted at index 0 for that alias's deployments, even if the legacy table does not flag the model

#### Scenario: Legacy behavior without alias profile
- **WHEN** an alias has no alias profile injection settings
- **THEN** injection follows the legacy table and the global operator prompt exactly as before

### Requirement: Non-chat paths unaffected

The system SHALL NOT modify the body of any request whose path is not a chat-completion path, regardless of injection configuration.

#### Scenario: Models endpoint

- **WHEN** a client calls the models listing endpoint
- **THEN** the response is returned without any prompt injection attempted

### Requirement: Malformed chat body rejected

The system SHALL reject a chat-completions request with HTTP 400 when its body cannot be parsed as a chat completion JSON object with a valid `messages` array.

#### Scenario: Unparseable body

- **WHEN** a client sends non-JSON to the chat-completions endpoint
- **THEN** the system returns HTTP 400 without contacting upstream

### Requirement: No gateway-internal fields leak upstream

The system SHALL NOT add any gateway-internal bookkeeping field to the upstream request body; only the `model` rewrite and the optional operator system message may differ from the client's body.

#### Scenario: No extra fields

- **WHEN** a flagged request is forwarded upstream
- **THEN** the upstream body object contains exactly the client's fields (with `model` rewritten) plus at most the changes above, and no field naming gateway internals
