# Spec Delta — config

## Purpose

Mutasi admin memakai jalur swap yang sama dengan hot reload file.

### ADDED Requirements

#### Requirement: Programmatic config mutation via swap

The system SHALL apply every Admin API mutation by cloning the active configuration, modifying it, validating it, and swapping it in through the same atomic path as file hot-reload; a mutation that fails validation or client construction SHALL leave the entire previous configuration active.

##### Scenario: Invalid mutation rejected atomically

- **WHEN** an admin mutation would produce an invalid configuration
- **THEN** the previous configuration remains fully active and the error is returned structured
