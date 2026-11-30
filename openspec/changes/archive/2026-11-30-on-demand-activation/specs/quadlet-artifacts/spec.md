## MODIFIED Requirements

### Requirement: Unit lifecycle on create
For a newly desired artifact, the plan SHALL write the file, run a daemon-reload and start the runtime unit, except that volumes, socket drop-ins, config payloads, socket-activated containers, templates, on-demand units and mounts with an automount companion get no start step of their own, and config payloads get no daemon-reload.

#### Scenario: New container
- **WHEN** `alpha.container` is added to desired state
- **THEN** the plan writes it, reloads systemd and starts `alpha.service`

#### Scenario: New template
- **WHEN** `site-build@.container` is added to desired state
- **THEN** the plan writes it and reloads systemd, and does not start `site-build@.service`

#### Scenario: New on-demand container
- **WHEN** `site-deploy.container` with `[X-CoreOps] Activation=on-demand` is added to desired state
- **THEN** the plan writes it and reloads systemd, and does not start `site-deploy.service`

### Requirement: Unit lifecycle on change
For an artifact whose desired contents differ from the host file, core-ops SHALL rewrite the file, run a daemon-reload and restart the runtime unit, with the same exceptions as on create. The running instances of a changed template are handled as defined by `unit-activation`; a running on-demand unit keeps its old definition until its next activation.

#### Scenario: Changed container
- **WHEN** the desired contents of `alpha.container` differ from the file on the host
- **THEN** the plan rewrites it, reloads systemd and restarts `alpha.service`

#### Scenario: Changed template
- **WHEN** the desired contents of `site-build@.container` differ from the file on the host
- **THEN** the plan rewrites it and reloads systemd, and does not restart `site-build@.service`
