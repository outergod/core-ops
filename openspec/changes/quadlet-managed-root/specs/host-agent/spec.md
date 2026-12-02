## MODIFIED Requirements

### Requirement: Agent Configuration
`core-ops agent` SHALL accept `--quadlet-dir`, `--systemd-unit-dir`, `--host`, `--audit-dir`, `--state-file`, `--lock-path` and `--no-reload`. When a flag is absent the agent SHALL fall back to `CORE_OPS_QUADLET_DIR`, `CORE_OPS_SYSTEMD_UNIT_DIR`, `CORE_OPS_HOST`, `CORE_OPS_AUDIT_DIR`, `CORE_OPS_STATE_FILE` and `CORE_OPS_LOCK_PATH` respectively; a flag SHALL take precedence over its variable.

#### Scenario: Defaults
- **WHEN** `core-ops agent` runs with no flags and none of the variables set
- **THEN** it uses `/etc/containers/systemd/core-ops` as Quadlet directory, `/etc/systemd/system` as systemd unit directory, `/var/lib/core-ops/status.json` as status snapshot path and `/run/core-ops/agent.lock` as lock file, writes no audit record files, and reloads systemd after applying changes

#### Scenario: Environment override from a drop-in
- **WHEN** a service drop-in sets `Environment=CORE_OPS_QUADLET_DIR=/srv/quadlets` and no `--quadlet-dir` flag is given
- **THEN** the agent reconciles Quadlet files in `/srv/quadlets`

#### Scenario: Flag wins over environment
- **WHEN** `CORE_OPS_LOCK_PATH=/tmp/a.lock` is set and the agent runs with `--lock-path /tmp/b.lock`
- **THEN** the agent uses `/tmp/b.lock` as its lock file

#### Scenario: Skip daemon reload
- **WHEN** the agent runs with `--no-reload`
- **THEN** it does not run a systemd daemon-reload after applying changes
