## ADDED Requirements

### Requirement: Plan entry activated service
The entry of a created or changed socket, or of an added or changed socket drop-in, SHALL carry `activated_service` when quadlet-artifacts Socket start and restart sequence stops and starts the service its socket activates: an object with `unit`, the runtime service name, and `disposition` `stop_start`. No other entry SHALL carry `activated_service`, and it SHALL NOT add a plan entry for the service or change any summary count.

#### Scenario: Socket changes while its service runs
- **WHEN** `traefik.socket` changes, `traefik.service` is active and `plan --json` runs
- **THEN** the `traefik.socket` entry has action `update` and `activated_service` `{"unit": "traefik.service", "disposition": "stop_start"}`, and no entry exists for `traefik.service`

#### Scenario: Socket added to a running service
- **WHEN** `app.socket` is newly added to desired state, `app.service` is active and `plan --json` runs
- **THEN** the `app.socket` entry has action `create` and `activated_service` `{"unit": "app.service", "disposition": "stop_start"}`

#### Scenario: Socket changes while its service is inactive
- **WHEN** `traefik.socket` changes and `traefik.service` is inactive
- **THEN** the `traefik.socket` entry has no `activated_service` field

#### Scenario: Only a drop-in changes
- **WHEN** `alpha.socket.d/10-listen.conf` changes, `alpha.socket` is unchanged and `alpha.service` is active
- **THEN** the drop-in's entry carries `activated_service` for `alpha.service` and the `no_op` entry of `alpha.socket` does not

#### Scenario: Two sockets activate one running service
- **WHEN** `http.socket` and `https.socket` both change and both activate the active `traefik.service`
- **THEN** both socket entries carry `activated_service` for `traefik.service`

### Requirement: Plan activated service line
Beneath an entry with `activated_service`, human plan output SHALL print one indented line `service <unit> will be stopped for the socket change and started again`, after the entry line and before any diff evidence.

#### Scenario: Socket changes while its service runs
- **WHEN** `traefik.socket` changes, `traefik.service` is active and `core-ops plan` runs
- **THEN** beneath `[~] socket/traefik.socket` the plan prints `service traefik.service will be stopped for the socket change and started again`, followed by the `Δ` evidence

### Requirement: Apply attributes activated service steps to the socket
Apply SHALL report the stop and start of an activated service as part of the first entry in plan order that carries it in `activated_service`, and live progress for that entry SHALL complete only after the start. A failed stop or start SHALL be reported as an execution failure of that entry whose message names the service. These steps SHALL NOT add events or summary counts of their own.

#### Scenario: Restart sequence succeeds
- **WHEN** `core-ops apply` updates `traefik.socket` while `traefik.service` runs
- **THEN** the output shows `socket/traefik.socket` `updating...` and then `updated` once `traefik.service` started again, shows no entry for `traefik.service`, and the summary counts one update

#### Scenario: Service start fails
- **WHEN** `systemctl start traefik.service` fails during that apply
- **THEN** the failure block names `socket/traefik.socket`, its message contains `traefik.service`, and apply exits 1

## MODIFIED Requirements

### Requirement: Plan JSON document
`plan --json` SHALL print an object with `view_kind` `plan`, `revision_context`, `summary` and `entries`, and no other top-level field. `entries` SHALL hold one entry per managed object in deterministic plan order, including unchanged objects and objects to delete. Each entry SHALL have `object`, `action`, `causes`, `dependencies`, `order_index` (0-based and consecutive), `unchanged` (true only for `no_op`) and, when applicable, `diff`, `instances` and `activated_service`.

#### Scenario: Update and dependent restart are separate entries
- **WHEN** a config file changes and a container that depends on it must restart
- **THEN** `entries` holds one `update` entry for the config file and one `restart` entry for the container, each with its own causes

#### Scenario: No legacy diff list
- **WHEN** `plan --json` runs
- **THEN** the document has no top-level `diffs` field

#### Scenario: Template update with a running instance
- **WHEN** `site-build@.container` changes while `site-build@main.service` runs
- **THEN** the template's entry has action `update` and an `instances` array, and no entry exists for `site-build@main.service`
