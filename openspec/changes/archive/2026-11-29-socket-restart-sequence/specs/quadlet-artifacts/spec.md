## ADDED Requirements

### Requirement: Socket start and restart sequence
When a socket is created, or an existing socket's base unit changes or one of its drop-ins is added or changed, the plan SHALL start or restart that socket exactly once. If the service it activates, resolved as in Socket-activated service verification, was active before apply, the plan SHALL stop that service first and start it again afterwards. Otherwise the plan SHALL NOT start or stop that service on the socket's behalf, except as Socket-activated containers requires.

#### Scenario: Listen address changes while the service runs
- **WHEN** `traefik.socket` exists on the host, its desired `ListenStream=` changes from `8080` to `127.0.0.1:8080`, and `traefik.service` is active
- **THEN** apply stops `traefik.service`, restarts `traefik.socket` and starts `traefik.service`, and afterwards both are active and the socket listens on `127.0.0.1:8080`

#### Scenario: Listen address changes while the service is inactive
- **WHEN** `traefik.socket` exists on the host, its desired `ListenStream=` changes, and `traefik.service` is inactive
- **THEN** apply restarts `traefik.socket`, neither starts nor stops `traefik.service`, and `traefik.service` stays inactive until a connection activates it

#### Scenario: Failed service counts as not active
- **WHEN** `alpha.socket` changes and `alpha.service` is failed
- **THEN** the plan restarts `alpha.socket` and contains no stop or start of `alpha.service` on the socket's behalf

#### Scenario: Drop-in names the activated service
- **WHEN** `http.socket` changes, its desired drop-in `20-x.conf` sets `Service=traefik.service`, and `traefik.service` is active
- **THEN** the plan stops and starts `traefik.service` around the restart of `http.socket`, and contains no stop or start of `http.service`

#### Scenario: Base unit and drop-in change together
- **WHEN** both `alpha.socket` and `alpha.socket.d/10-listen.conf` differ from the host files
- **THEN** the plan restarts `alpha.socket` exactly once

#### Scenario: Socket added to a running service
- **WHEN** `app.socket` is newly added to desired state, `app.container` is unchanged and `app.service` is active
- **THEN** apply stops `app.service`, starts `app.socket` and starts `app.service` exactly once, and afterwards both are active

#### Scenario: Socket added while its service is inactive
- **WHEN** `job.socket` is newly added to desired state, no `job.container` is desired and `job.service` is inactive
- **THEN** the plan starts `job.socket` and contains no stop or start of `job.service`

#### Scenario: Socket and its drop-in added together
- **WHEN** `alpha.socket` and `alpha.socket.d/10-listen.conf` are both newly added to desired state
- **THEN** the plan starts or restarts `alpha.socket` exactly once

#### Scenario: Template socket names a shared service
- **WHEN** a drop-in under `app@.socket.d/` changes, `app@.socket` sets `Service=shared.service`, and `shared.service` is active
- **THEN** the plan contains no start, stop or restart of `app@.socket` or `shared.service`

### Requirement: Socket restart ordering
When the plan starts or restarts sockets under Socket start and restart sequence, each stop of a service those sockets activate SHALL precede those socket starts and restarts. Each start or restart of that service, whether from that sequence, from Socket-activated containers or from its container's own diff, SHALL be emitted once, after all diff actions and before config-driven restarts.

#### Scenario: Two sockets activate one running service
- **WHEN** `http.socket` and `https.socket` both activate the active `traefik.service` and both change
- **THEN** apply stops `traefik.service` before restarting either socket, restarts both sockets, and only then starts `traefik.service`, exactly once

#### Scenario: Container and socket change while the service runs
- **WHEN** `app.socket` and `app.container` both change and `app.service` is active
- **THEN** apply stops `app.service`, restarts `app.socket`, and then restarts `app.service` exactly once, with no start or restart of `app.service` before the socket restart

#### Scenario: Socket added while its changed container's service runs
- **WHEN** `app.socket` is newly added, `app.container` changes and `app.service` is active
- **THEN** apply stops `app.service`, starts `app.socket`, and then restarts `app.service` exactly once

#### Scenario: Container and socket change while the service is inactive
- **WHEN** `app.socket` and `app.container` both change and `app.service` is inactive
- **THEN** apply restarts `app.socket` before it restarts `app.service`, and restarts `app.service` exactly once

### Requirement: Socket service runtime state is observed
Observed state SHALL include the runtime state of the service each desired socket activates, resolved as in Socket-activated service verification, even when no managed artifact owns that service. A service that systemd reports as not found SHALL count as inactive, and a resolved name that is a template unit SHALL count as inactive without being queried. Observing a service this way SHALL NOT make it a managed artifact, a plan entry or a verification target.

#### Scenario: Socket activates an unmanaged service
- **WHEN** `http.socket` changes, its `Service=legacy.service` names a service that no managed artifact owns, and `legacy.service` is active
- **THEN** the plan stops `legacy.service`, restarts `http.socket` and starts `legacy.service`, and `legacy.service` has no plan entry and no verification result

#### Scenario: Activated service does not exist
- **WHEN** `echo.socket` sets no `Service=`, changes, and systemd reports `echo.service` as not found
- **THEN** `echo.service` counts as inactive and the plan restarts only `echo.socket`

#### Scenario: Activated service names a template
- **WHEN** `job.socket` changes and its `Service=` resolves to the template unit `job@.service`
- **THEN** core-ops does not query `job@.service`, counts it as inactive, and the plan restarts only `job.socket`

### Requirement: Accepting sockets activate no shared service
A socket whose `Accept=` resolves to true, across the base unit and its desired drop-ins with the last assignment winning, SHALL be started or restarted under Socket start and restart sequence without a stop or start of any service on its behalf. Its same-stem service SHALL NOT be observed as Socket service runtime state is observed describes.

#### Scenario: Accepting socket changes while a same-stem service runs
- **WHEN** `echo.socket` sets `Accept=yes`, changes, and an unrelated `echo.service` is active
- **THEN** the plan restarts only `echo.socket`, core-ops does not query `echo.service`, and the `echo.socket` entry has no `activated_service`

#### Scenario: Accept set in a drop-in
- **WHEN** `echo.socket` changes and its desired drop-in `10-accept.conf` sets `Accept=true`
- **THEN** the plan restarts only `echo.socket`

#### Scenario: Whitespace around the Accept assignment
- **WHEN** `echo.socket` changes and its desired drop-in sets `Accept = yes`
- **THEN** the plan restarts only `echo.socket`

## MODIFIED Requirements

### Requirement: Socket drop-in changes restart the socket
For a socket drop-in that is added or whose contents changed, core-ops SHALL write the drop-in file, run a daemon-reload and restart the owning `.socket` unit, following Socket start and restart sequence; the drop-in itself is never started or stopped.

#### Scenario: Drop-in changed
- **WHEN** the desired contents of `alpha.socket.d/10-listen.conf` differ from the file on the host
- **THEN** the plan rewrites the file, reloads systemd and restarts `alpha.socket`

#### Scenario: Drop-in changed while the service runs
- **WHEN** the desired contents of `alpha.socket.d/10-listen.conf` differ from the file on the host and `alpha.service` is active
- **THEN** the plan rewrites the file, reloads systemd, stops `alpha.service`, restarts `alpha.socket` and then starts `alpha.service`

### Requirement: Socket-activated containers
A container is socket-activated when a `.socket` with the same stem is in desired state. The plan SHALL NOT start or stop such a container's service for the container's own create or removal, and on a container change SHALL restart `<stem>.service` once. When a socket is created and a same-stem container is desired, the plan SHALL also start `<stem>.service` after the socket start. The socket's service also follows Socket start and restart sequence; a start both rules require is emitted once.

#### Scenario: Socket-activated container changes
- **WHEN** `app.socket` and `app.container` are desired and only `app.container` changed
- **THEN** the plan restarts `app.service` exactly once

#### Scenario: Socket created alongside its container
- **WHEN** `app.socket` and `app.container` are both new and `core-ops apply` runs
- **THEN** the plan starts `app.socket` and `app.service` with no start step of its own for `app.container`, and a runtime recovery start for `app.container` runs `systemctl start app.service` again

#### Scenario: Socket changes while its container's service is inactive
- **WHEN** `app.socket` changes, `app.container` is unchanged and `app.service` is inactive
- **THEN** the plan restarts `app.socket` and contains no start of `app.service`

### Requirement: Socket-activated service verification
core-ops SHALL accept an inactive service as verified when at least one `.socket` that activates it is active, and SHALL never accept a failed service. A socket activates the service named by the last `Service=` assignment across the base unit and its desired drop-ins in file-name order; with no assignment, or after an empty `Service=`, it activates `<socket-stem>.service`.

#### Scenario: Inactive service behind active socket
- **WHEN** `traefik.service` is inactive and `traefik.socket`, which activates it, is active
- **THEN** verification of the service succeeds

#### Scenario: Failed service behind active socket
- **WHEN** `traefik.service` is failed and its socket is active
- **THEN** verification of the service fails

#### Scenario: Drop-in overrides the activated service
- **WHEN** `http.socket` has `Service=a.service` and its drop-in `20-x.conf` sets `Service=b.service`
- **THEN** `http.socket` is treated as activating `b.service`

#### Scenario: Whitespace around the assignment
- **WHEN** `http.socket` contains `Service = traefik.service`
- **THEN** `http.socket` is treated as activating `traefik.service`
