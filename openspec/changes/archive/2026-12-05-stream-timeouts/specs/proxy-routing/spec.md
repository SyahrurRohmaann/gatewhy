# Spec Delta — proxy-routing

## Purpose

Relay streaming mengenal deadline TTFT dan idle opsional;
melampauinya mengakhiri stream dengan error terminal terstruktur
yang sudah ada. Default mati (0) mempertahankan perilaku lama.

### ADDED Requirements

#### Requirement: Stream TTFT timeout
The system SHALL, when `[upstream].stream_ttft_timeout_secs` is set above 0, end a streaming relay with the structured terminal error event (and no `[DONE]`, no usage record) if no upstream byte arrives within that many seconds of the relay starting.

##### Scenario: No first byte within TTFT budget
- **WHEN** `stream_ttft_timeout_secs` is set and the upstream sends nothing within the budget
- **THEN** the client receives one terminal error data event, the stream ends without `[DONE]`, and no usage is recorded

#### Requirement: Stream idle timeout
The system SHALL, when `[upstream].stream_idle_timeout_secs` is set above 0, end a streaming relay with the structured terminal error event (and no `[DONE]`, no usage record) if the gap between successive upstream bytes exceeds that many seconds. Heartbeat `: ping` comments continue to be injected below the active timeout threshold.

##### Scenario: Silent gap exceeds idle budget
- **WHEN** `stream_idle_timeout_secs` is set and the upstream goes silent longer than the budget after at least one byte
- **THEN** already-relayed chunks reach the client, followed by exactly one terminal error data event, and the stream ends without `[DONE]`

##### Scenario: Timeouts disabled by default
- **WHEN** both timeouts are 0 (the default)
- **THEN** streaming behavior is unchanged from before this requirement (heartbeat only)
