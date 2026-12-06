# Spec Delta — config

## Purpose

Section `[share]` untuk lokasi store persisten.

### ADDED Requirements

#### Requirement: Share store configuration
The system SHALL accept `[share].data_dir` (default `./shares`) naming the directory holding one JSON file per share. The directory SHALL be created on first write.

##### Scenario: Default location
- **WHEN** no `[share]` section is configured
- **THEN** shares are stored under `./shares` relative to the working directory
