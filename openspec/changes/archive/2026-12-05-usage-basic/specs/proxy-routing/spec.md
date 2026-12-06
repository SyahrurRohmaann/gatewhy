# Spec Delta — proxy-routing

## Purpose

Memastikan usage token diminta dari upstream streaming dan dicatat dalam
bentuk terstruktur untuk setiap request yang selesai, tanpa mengubah
bentuk respons ke klien.

### ADDED Requirements

#### Requirement: Streaming usage requested by default

The system SHALL set `stream_options.include_usage` to `true` on the upstream body of a streaming request when the client has not set that field, and SHALL NOT overwrite an explicit client value.

##### Scenario: Client did not set include_usage

- **WHEN** a streaming request arrives without `stream_options.include_usage`
- **THEN** the upstream body carries `stream_options.include_usage: true`

##### Scenario: Client set include_usage false

- **WHEN** a streaming request arrives with `stream_options.include_usage: false`
- **THEN** the upstream body still carries `false`

##### Scenario: Non-streaming request untouched

- **WHEN** a non-streaming request arrives
- **THEN** no `stream_options` field is added by the gateway

#### Requirement: Usage recorded for completed requests

The system SHALL record one structured tracing event per completed request carrying the client alias, upstream model name, pool key name, stream flag, status, and token counts (`prompt_tokens`, `completion_tokens`, `total_tokens`) when the upstream response provides them, and SHALL NOT include request/response bodies or secret values in that record.

##### Scenario: Non-streaming usage recorded and passed through

- **WHEN** upstream returns a JSON completion containing `usage`
- **THEN** the client receives the response with `usage` intact (model rewritten to the alias as before) and one structured usage record is emitted

##### Scenario: Streaming final usage recorded

- **WHEN** a streaming response ends normally and its final data chunk carries `usage`
- **THEN** one structured usage record is emitted with those token counts, and the client still receives every chunk unmodified apart from the model rewrite

##### Scenario: No usage available

- **WHEN** a completed response carries no `usage` object
- **THEN** the request completes normally for the client and no usage counts are recorded for it
