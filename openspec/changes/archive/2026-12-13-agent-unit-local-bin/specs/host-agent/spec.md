## MODIFIED Requirements

### Requirement: Systemd Service Unit
The repository SHALL ship `systemd/core-ops.service`, a `Type=oneshot` unit whose `ExecStart` is `/usr/local/bin/core-ops agent` with no repository or ref arguments. The path SHALL be the binary install path documented in the README. The unit SHALL want and be ordered after `network-online.target`, SHALL be installable into `multi-user.target`, and SHALL carry commented-out `Environment=` examples for `CORE_OPS_QUADLET_DIR`, `CORE_OPS_STATE_FILE` and `CORE_OPS_AUDIT_DIR`.

#### Scenario: Service invocation
- **WHEN** systemd starts `core-ops.service`
- **THEN** it runs `/usr/local/bin/core-ops agent` once and the unit becomes inactive when the run exits

#### Scenario: No repository flags in the unit
- **WHEN** `systemd/core-ops.service` is inspected
- **THEN** it does not contain `--repo` or `--rev` and its `ExecStart` invokes `core-ops agent`

#### Scenario: Unit matches the documented install path
- **WHEN** the README's binary installation command is `install -m 0755 core-ops-linux-<arch> /usr/local/bin/core-ops`
- **THEN** the `ExecStart` of `systemd/core-ops.service` runs that same path
