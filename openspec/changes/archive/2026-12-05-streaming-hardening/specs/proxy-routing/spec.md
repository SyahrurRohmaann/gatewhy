# Spec Delta — proxy-routing

## Purpose

Relay SSE yang tahan terhadap perantara ber-idle-timeout, dapat dibaca
mesin saat gagal di tengah jalan, dan berhenti deterministik saat klien
pergi — tanpa mengubah semantik rewrite yang ada (hanya field `model`).

### ADDED Requirements

#### Requirement: Streaming heartbeat

The system SHALL inject an SSE comment line (`: ping`) into a streaming response whenever the upstream has been silent for longer than `[upstream].stream_heartbeat_secs`, and SHALL NOT inject heartbeat data events.

##### Scenario: Slow upstream kept alive

- **WHEN** a streaming upstream sends no chunk for longer than the configured heartbeat interval
- **THEN** the client receives `: ping` comment lines keeping the connection alive, followed by the upstream chunks unmodified (apart from model rewrite)

##### Scenario: Normal completion unaffected

- **WHEN** a streaming upstream completes normally with `[DONE]`
- **THEN** no event is emitted after `[DONE]` and the stream ends as before

#### Requirement: Anti-buffering header on streaming responses

The system SHALL set `X-Accel-Buffering: no` on streaming (SSE) responses.

##### Scenario: Streaming response header

- **WHEN** a client requests `stream: true` and upstream returns 200
- **THEN** the response carries `X-Accel-Buffering: no` and `Content-Type: text/event-stream`

#### Requirement: Structured mid-stream error event

The system SHALL, when the upstream stream fails mid-relay, emit a final SSE data event carrying a JSON error object (`{"error": {"message": ..., "type": "upstream_error"}}`) and then end the stream, without emitting `[DONE]`.

##### Scenario: Upstream stream interrupted

- **WHEN** upstream sends at least one chunk and then the stream errors
- **THEN** the client receives the valid chunks, then exactly one terminal error data event, and the stream ends without `[DONE]`

#### Requirement: Disconnect cancels upstream work

The system SHALL stop pulling from the upstream stream when the client disconnects, so the upstream request is cancelled promptly rather than running to completion unattended.

##### Scenario: Client disconnects mid-stream

- **WHEN** a client disconnects while a streaming response is in progress
- **THEN** the upstream streaming work is cancelled shortly after the disconnect instead of continuing to consume the upstream response
