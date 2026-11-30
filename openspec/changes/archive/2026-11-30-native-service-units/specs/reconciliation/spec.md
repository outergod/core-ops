## MODIFIED Requirements

### Requirement: Action ordering by artifact kind
The executable plan SHALL sort diffs by (kind rank, unit name). Add and change ranks are: config file, mount, automount, volume, network, target, path, container, native service, socket drop-in, socket, timer, pod. Remove ranks are: timer, socket drop-in, socket, path, native service, container, target, network, volume, automount, mount, config file, pod. Each diff's actions SHALL stay contiguous in that order. Config-driven restarts and runtime recovery starts SHALL follow all diff actions.

#### Scenario: Kinds are ordered for creation
- **WHEN** a socket, a container, a network and a volume are all new
- **THEN** the volume actions come first, then the network, then the container, then the socket

#### Scenario: Same-kind diffs are ordered by name
- **WHEN** two new containers `beta.container` and `alpha.container` are planned
- **THEN** all actions for `alpha.container` come before those for `beta.container`

#### Scenario: Native service before its timer
- **WHEN** a native `cleanup.service` and `cleanup.timer` are both new
- **THEN** the actions for `cleanup.service` come before those for `cleanup.timer`
