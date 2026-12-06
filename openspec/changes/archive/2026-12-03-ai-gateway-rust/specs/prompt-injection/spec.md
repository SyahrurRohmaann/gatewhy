# Spec Delta

## Purpose

Menjamin prompt tambahan milik operator selalu hadir di setiap request chat yang diteruskan ke upstream, dengan menggabungkannya ke system message yang sudah ada. Ini membuat klien tidak bisa melewati instruksi operasional tanpa mengubah kode klien.

## ADDED Requirements

### Requirement: Operator prompt merged into system message
The system SHALL append the configured operator system prompt to the first existing message whose role is `system` before forwarding the request upstream.

#### Scenario: Existing system message
- **WHEN** a request contains `messages[0]` with role `system` and content "You are helpful"
- **THEN** the upstream request carries a system message whose content ends with the configured operator prompt appended after a newline

#### Scenario: Operator prompt empty
- **WHEN** the configured operator prompt is empty or whitespace-only
- **THEN** the request is forwarded unchanged with no modification to any message

### Requirement: Insert system message when absent
The system SHALL insert a new system message at index 0 containing only the operator prompt when the request has no message with role `system`.

#### Scenario: No system message
- **WHEN** a request's messages contain only a user message
- **THEN** the upstream request has a `system` message at index 0 with exactly the operator prompt

### Requirement: Injection scoped by model
The system SHALL apply prompt injection only to requests whose resolved model is configured to receive the operator prompt, and SHALL forward all other models without modification.

#### Scenario: Model flagged for injection
- **WHEN** a request uses model alias "vip-model" which is configured with injection enabled
- **THEN** the operator prompt is merged into the upstream messages

#### Scenario: Model not flagged
- **WHEN** a request uses a model that is not configured for injection
- **THEN** the request is forwarded with messages unchanged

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
