# Spec Delta — config

## Purpose

Reload yang valid wajib berlaku penuh termasuk HTTP client-nya;
reload yang gagal membangun client ditolak utuh seperti config rusak.

### MODIFIED Requirements

#### Requirement: Hot reload
The system SHALL watch the configuration file and SHALL atomically apply a new configuration when the file changes, without restarting the process or interrupting in-flight requests. The watcher SHALL stop when the process shutdown signal fires. A valid reload SHALL also rebuild the upstream HTTP client so that `[upstream]` proxy and timeout changes take effect without a restart; if building the new client fails, the entire reload SHALL be rejected and the previous configuration and client SHALL remain active.

##### Scenario: Config file changed
- **WHEN** the config file is edited and saved
- **THEN** subsequent requests observe the new pool, prompt, aliases, and gateway key without a restart

##### Scenario: Malformed reload keeps old config
- **WHEN** the config file is saved with invalid content
- **THEN** the previous valid configuration continues to serve and the system logs the reload error

##### Scenario: Watcher stops with the process
- **WHEN** process shutdown is triggered
- **THEN** config watching ends together with serving, rather than continuing as a detached task

##### Scenario: Client rebuild failure rejects reload
- **WHEN** a reloaded config contains an invalid `[upstream].proxy].url`
- **THEN** the reload is rejected as a whole, the previous configuration and HTTP client remain active, and subsequent requests behave exactly as before the reload attempt

##### Scenario: Timeout change applies without restart
- **WHEN** a valid reload changes `[upstream].request_timeout_secs`
- **THEN** subsequent requests use the new timeout without a process restart
