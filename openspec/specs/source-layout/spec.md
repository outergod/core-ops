# source-layout Specification

## Purpose

Defines the on-disk shape of a core-ops desired-state source repository and how core-ops evaluates it into the concrete desired state for one host. Also covers the errors the loader reports when a repository does not conform.

## Requirements

### Requirement: Repository root layout
A source repository SHALL contain a `services/` directory and a `hosts/` directory at its root. Any other root directory SHALL be tolerated only if its name begins with `_` or `.`. Files at the root SHALL be tolerated. Any other root directory SHALL be rejected as a legacy layout artifact. A missing `services/` or `hosts/` SHALL fail the load and name the missing path.

#### Scenario: Reserved and file entries at the root are tolerated
- **WHEN** the root contains `services/`, `hosts/`, `.git/`, `_local/` and `README.md`
- **THEN** the repository loads

#### Scenario: Unknown root directory is rejected
- **WHEN** the root contains a directory `servcies/` next to `services/` and `hosts/`
- **THEN** the load fails with `legacy layout artifact: <path>/servcies`

#### Scenario: Missing hosts directory
- **WHEN** the root contains `services/` but no `hosts/`
- **THEN** the load fails with `missing hosts dir: <path>/hosts`

### Requirement: Legacy layout artifacts are rejected
The loader SHALL refuse to load a repository that contains a pre-016 layout artifact: a root `quadlets/` directory, a `services/<svc>/quadlet-overrides/` directory, an `overrides` entry in the selected host's directory, a `*.d/` directory directly under `services/<svc>/`, or a non-hidden file directly under `services/<svc>/` other than `service.yaml`. The error SHALL name the path and reference `scripts/migrate-legacy-source-repo.sh`.

#### Scenario: Root quadlets directory
- **WHEN** the repository root contains `quadlets/`
- **THEN** the load fails with `legacy layout artifact: <path>/quadlets (run scripts/migrate-legacy-source-repo.sh)`

#### Scenario: Split drop-in directory
- **WHEN** `services/alpha/quadlet-overrides/` exists
- **THEN** the load fails with a legacy layout artifact error naming that directory

#### Scenario: Legacy host overrides directory
- **WHEN** the selected host's directory contains `overrides/`
- **THEN** the load fails with a legacy layout artifact error naming that directory

### Requirement: Service catalog
Every service directory under `services/` SHALL be loaded and validated, whether or not the host selects it. Entries whose name begins with `.` SHALL be ignored. Any other entry SHALL be a directory, and its name is the service identifier. A regular file directly under `services/` SHALL be rejected as a legacy layout artifact.

#### Scenario: Unselected service is still validated
- **WHEN** the host selects only `alpha` and `services/gamma/service.yaml` contains an unknown key
- **THEN** the load fails with an invalid service manifest error naming `services/gamma/service.yaml`

#### Scenario: Hidden entry under services is ignored
- **WHEN** `services/.hidden/` exists next to valid services
- **THEN** the repository loads and `.hidden` is not a service

#### Scenario: File directly under services
- **WHEN** `services/README` is a regular file
- **THEN** the load fails with `legacy layout artifact: <path>/services/README`

### Requirement: Identifier rules
Service identifiers, the selected host identifier and `config-root` values SHALL match `[A-Za-z0-9][A-Za-z0-9._-]*`. A value that begins with `_` or `.` SHALL fail with `reserved name '<name>' (must not begin with '_' or '.')`. Any other value that does not match SHALL fail with `invalid identifier '<name>' (must match [A-Za-z0-9][A-Za-z0-9._-]*)`.

#### Scenario: Reserved service identifier
- **WHEN** `services/_meta/` exists
- **THEN** the load fails with `reserved name '_meta' (must not begin with '_' or '.')`

#### Scenario: Config root containing a slash
- **WHEN** a `service.yaml` declares `config-root: a/b`
- **THEN** the load fails with `invalid identifier 'a/b' (must match [A-Za-z0-9][A-Za-z0-9._-]*)`

#### Scenario: Reserved host identifier
- **WHEN** the selected host identifier is `_metadata` and `hosts/_metadata/host.yaml` exists
- **THEN** the load fails with `reserved name '_metadata' (must not begin with '_' or '.')`

#### Scenario: Identifier with a space
- **WHEN** `services/bad name/` exists
- **THEN** the load fails with `invalid identifier 'bad name' (must match [A-Za-z0-9][A-Za-z0-9._-]*)`

### Requirement: Service directory contents
A service directory SHALL contain only an optional `service.yaml` file and the payload-kind directories `quadlet/`, `systemd/` and `config/`, each of them optional. Entries whose name begins with `.` SHALL be ignored. A directory whose name begins with `_` SHALL fail with a reserved name error. Any other directory SHALL be rejected as a legacy layout artifact.

#### Scenario: Reserved subdirectory in a service
- **WHEN** `services/alpha/_notes/` exists
- **THEN** the load fails with `reserved name '_notes' (must not begin with '_' or '.')`

#### Scenario: Unknown payload-kind directory
- **WHEN** `services/alpha/scripts/` exists
- **THEN** the load fails with a legacy layout artifact error naming that directory

### Requirement: Service manifest schema
`services/<svc>/service.yaml` SHALL be optional. When present, it SHALL contain exactly one key, `config-root`, whose value is a non-empty scalar taken as text (a YAML number such as `123` is accepted as `123`). An unknown key, a missing `config-root`, an empty value or a YAML syntax error SHALL fail the load with `invalid service manifest: <path>: <detail>`. The detail SHALL name the offending key or the line and column.

#### Scenario: Unknown key
- **WHEN** `service.yaml` contains `bogus: 1`
- **THEN** the load fails with `invalid service manifest: <path>/service.yaml: unknown field` naming `bogus` and the expected `config-root`

#### Scenario: Empty manifest
- **WHEN** `service.yaml` is empty
- **THEN** the load fails with an invalid service manifest error reporting the missing field `config-root`

#### Scenario: Empty config root
- **WHEN** `service.yaml` contains `config-root: ''`
- **THEN** the load fails with `invalid service manifest: <path>: config-root is empty`

### Requirement: Config payload destination
Each file under `services/<svc>/config/` SHALL deploy to `/etc/<config-root>/<rel>`, where `<rel>` is the file's path relative to `config/`. Subdirectories SHALL be walked recursively and hidden files SHALL be included. `<config-root>` SHALL come from `service.yaml` when present and SHALL default to the service identifier otherwise. A subdirectory named `etc` SHALL get no special treatment.

#### Scenario: Default config root
- **WHEN** service `whoami` has no `service.yaml` and contains `config/whoami.toml`
- **THEN** the desired state contains `/etc/whoami/whoami.toml`

#### Scenario: Variant config root
- **WHEN** service `traefik-dnschallenge` declares `config-root: traefik` and contains `config/dynamic/routers.toml`
- **THEN** the desired state contains `/etc/traefik/dynamic/routers.toml` and no path under `/etc/traefik-dnschallenge/`

#### Scenario: Literal etc subdirectory
- **WHEN** service `alpha` contains `config/etc/foo.conf`
- **THEN** the desired state contains `/etc/alpha/etc/foo.conf`

### Requirement: Config destinations stay within the config root
The loader SHALL reject a config file whose relative path contains a `..` segment, with `config file destination escapes /etc/<config-root>/: <path>`. It SHALL also reject any evaluated config destination outside `/etc/` with `validation failed: config path outside allowed root: <dest>`, and any destination containing the substring `..` anywhere, including inside a file or root name, with `validation failed: config path traversal not allowed: <dest>`.

#### Scenario: Nested config file stays rooted
- **WHEN** service `alpha` contains `config/a/b/c.conf`
- **THEN** its destination is `/etc/alpha/a/b/c.conf`

#### Scenario: Double dot inside a file name
- **WHEN** service `alpha` contains `config/a..b`
- **THEN** the load fails with `validation failed: config path traversal not allowed: /etc/alpha/a..b`

### Requirement: Payload files are UTF-8 text
Every payload file the loader reads, whether a unit, a drop-in or a config file, base or host overlay, SHALL be valid UTF-8. A file that is not valid UTF-8 SHALL fail the load with `repo io error: stream did not contain valid UTF-8`. Binary config payloads are therefore not supported.

#### Scenario: Binary config file
- **WHEN** `services/alpha/config/bin.dat` contains the bytes `0xFF 0xFE`
- **THEN** the load fails with `repo io error: stream did not contain valid UTF-8`

#### Scenario: Non-UTF-8 unit file
- **WHEN** `services/alpha/quadlet/alpha.container` contains the byte `0xFF`
- **THEN** the load fails with `repo io error: stream did not contain valid UTF-8`

### Requirement: Quadlet payload kind
Files directly under a service's `quadlet/` directory SHALL be Quadlet units with the extension `.container`, `.volume`, `.network` or `.pod`. A file with any other extension, or with none, SHALL fail with `quadlet payload kind cannot accept file: <path>`. Files whose name begins with `.` SHALL be ignored.

#### Scenario: Socket placed under quadlet
- **WHEN** `services/alpha/quadlet/foo.socket` exists
- **THEN** the load fails with `quadlet payload kind cannot accept file: <path>/quadlet/foo.socket`

### Requirement: Systemd payload kind
Files directly under a service's `systemd/` directory SHALL be native systemd units with the extension `.service`, `.socket`, `.mount`, `.automount`, `.timer`, `.target` or `.path`. A file with any other extension, or with none, SHALL fail with `systemd payload kind cannot accept file: <path>`. Files whose name begins with `.` SHALL be ignored.

#### Scenario: Timer, target and path units load
- **WHEN** a service's `systemd/` contains `a.timer`, `a.target` and `a.path`
- **THEN** all three appear in the desired state

#### Scenario: Container placed under systemd
- **WHEN** `services/alpha/systemd/foo.container` exists
- **THEN** the load fails with `systemd payload kind cannot accept file: <path>`

#### Scenario: Native service loads
- **WHEN** a service's `systemd/` contains `cleanup.service`
- **THEN** `cleanup.service` appears in the desired state as a native service

### Requirement: Drop-in directory shape
Subdirectories of `quadlet/` or `systemd/` SHALL be named `<unit>.<ext>.d`. `<ext>` SHALL be accepted by that payload kind, or the load fails with a payload-kind error. Any other subdirectory SHALL be rejected as a legacy layout artifact. Files in a drop-in directory SHALL end in `.conf`; any other file fails with `invalid drop-in: unsupported drop-in extension: <file>`. Hidden files and nested directories SHALL be ignored.

#### Scenario: Drop-in for the wrong payload kind
- **WHEN** `services/api/systemd/api.container.d/10.conf` exists
- **THEN** the load fails with a `systemd payload kind cannot accept file` error naming that directory

#### Scenario: Non-conf file in a drop-in directory
- **WHEN** `services/alpha/quadlet/alpha.container.d/10.txt` exists
- **THEN** the load fails with `invalid drop-in: unsupported drop-in extension: 10.txt`

#### Scenario: Misnamed drop-in directory
- **WHEN** `services/alpha/quadlet/foo.container.dropin/` exists
- **THEN** the load fails with a legacy layout artifact error naming that directory

### Requirement: Orphan drop-ins are rejected
Every drop-in, base or host overlay, SHALL target a unit file name that exists among the units of the host's selected services. A drop-in whose target does not exist SHALL fail the load with `validation failed: drop-in target does not exist: <unit>`.

#### Scenario: Drop-in without a parent unit
- **WHEN** `services/alpha/quadlet/ghost.container.d/10.conf` exists and no selected service defines `ghost.container`
- **THEN** the load fails with `validation failed: drop-in target does not exist: ghost.container`

### Requirement: Drop-ins merge into non-socket units
For every unit other than a `.socket`, evaluation SHALL append drop-in contents to the base unit contents. The unit's own service drop-ins SHALL come first, sorted by file name, then host overlay drop-ins, sorted by file name. A newline SHALL separate each drop-in from the preceding content when that content does not already end in one. The merged contents SHALL form a single desired unit.

#### Scenario: Base drop-ins before host drop-ins
- **WHEN** `alpha.container` has base drop-ins `20-b.conf` and `10-a.conf` and the host overlay adds `20-host.conf`
- **THEN** the desired `alpha.container` contains the base contents, then `10-a.conf`, `20-b.conf` and `20-host.conf` in that order

### Requirement: Socket drop-ins stay separate
For a `.socket` unit, each drop-in SHALL become a separate desired artifact named `<socket>.d/<file>`. The socket unit's own contents SHALL remain unmerged. This applies to base and host overlay drop-ins.

#### Scenario: Base and host socket drop-ins
- **WHEN** `alpha.socket` has base drop-in `50-base.conf` and host drop-in `90-host.conf`
- **THEN** the desired state contains `alpha.socket`, `alpha.socket.d/50-base.conf` and `alpha.socket.d/90-host.conf` as separate artifacts

### Requirement: Host socket drop-ins sort after base drop-ins
For each `.socket` target, every host overlay drop-in file name SHALL sort lexicographically after the greatest base drop-in file name for that target. Otherwise the load SHALL fail with `validation failed: host socket drop-in must sort after base drop-ins: target=<unit> host=<file> base_max=<file>`.

#### Scenario: Host socket drop-in sorts first
- **WHEN** `alpha.socket` has base drop-in `50-base.conf` and host drop-in `10-host.conf`
- **THEN** the load fails with `host socket drop-in must sort after base drop-ins: target=alpha.socket host=10-host.conf base_max=50-base.conf`

#### Scenario: Host socket drop-in sorts last
- **WHEN** `alpha.socket` has base drop-in `50-base.conf` and host drop-in `90-host.conf`
- **THEN** the repository loads

### Requirement: Payload contents are not templated
core-ops SHALL NOT apply templating, placeholder substitution or format-aware merging to unit, drop-in or config contents. Text such as `${FOO}` SHALL reach the desired state unchanged. A host config overlay SHALL replace the whole base file and SHALL NOT merge TOML, YAML or JSON content. Config file contents SHALL reach the desired state byte for byte.

#### Scenario: Config overlay replaces structured content
- **WHEN** base `config/app.yaml` contains `a: 1` and the host overlay's `config/app.yaml` contains `b: 2`
- **THEN** the desired `/etc/<root>/app.yaml` contains only `b: 2`

#### Scenario: Placeholder syntax is preserved
- **WHEN** a container unit contains `Environment=A=${FOO}`
- **THEN** the planned unit contents contain `Environment=A=${FOO}`

### Requirement: Host manifest schema
`hosts/<host>/host.yaml` SHALL exist and contain exactly the keys `host` (string) and `services` (list of service ids). The `host` value SHALL equal the host directory name. A missing file SHALL fail with `missing host declaration: <path>`. An unknown key, a missing key or a YAML error SHALL fail with `invalid host declaration: <detail>`. A name mismatch SHALL fail with `invalid host declaration: host field '<a>' does not match directory '<b>'`. An empty `services` list SHALL be accepted.

#### Scenario: Unknown key in host.yaml
- **WHEN** `host.yaml` contains `extra: 1`
- **THEN** the load fails with `invalid host declaration: unknown field` naming `extra`

#### Scenario: Host field mismatch
- **WHEN** `hosts/ulthar/host.yaml` declares `host: kadath`
- **THEN** the load fails with `invalid host declaration: host field 'kadath' does not match directory 'ulthar'`

#### Scenario: Empty service selection
- **WHEN** `host.yaml` declares `services: []`
- **THEN** the repository loads and the desired state contains no units or config files

### Requirement: Host identity resolution
The host identity that selects `hosts/<host>/` SHALL be resolved in this order: the `--host` flag, then a non-empty `CORE_OPS_HOST` environment variable, then the OS hostname. A blank `--host` value SHALL fall back to the OS hostname. An empty hostname with no override SHALL fail with `missing host identity`. A host identity with no `hosts/<host>/host.yaml` SHALL fail with `missing host declaration: <path>`.

#### Scenario: Explicit host flag
- **WHEN** an operator runs `core-ops plan --source-repo examples/01-caddy-whoami --host example`
- **THEN** core-ops evaluates `hosts/example/`

#### Scenario: Unknown host
- **WHEN** the resolved host identity is `nohost` and `hosts/nohost/` does not exist
- **THEN** the load fails with `missing host declaration: <path>/hosts/nohost/host.yaml`

### Requirement: Only the selected host is evaluated
The loader SHALL read only the resolved host's directory under `hosts/`. Directories of other hosts SHALL NOT be read or validated.

#### Scenario: Malformed sibling host
- **WHEN** the selected host is `h1` and `hosts/h2/host.yaml` is not valid YAML
- **THEN** the repository loads for `h1`

### Requirement: Host service selection
The desired state SHALL contain the artifacts and config files of exactly the services listed in the host's `services` list, and no others. A listed service with no directory under `services/` SHALL fail the load with `validation failed: host '<host>' selects undefined service '<svc>': services/<svc> does not exist`.

#### Scenario: Two hosts share a catalog
- **WHEN** host `kadath` selects `traefik` and `immich` and host `rlyeh` selects `traefik` and `vector` from the same `services/`
- **THEN** `kadath`'s desired state has no `vector.container` and `rlyeh`'s has no `immich.container` or `immich.volume`

#### Scenario: Undefined service
- **WHEN** `host.yaml` for `h1` lists `phantom` and `services/phantom/` does not exist
- **THEN** the load fails with `validation failed: host 'h1' selects undefined service 'phantom': services/phantom does not exist`

### Requirement: Host directory contents
The selected host's directory SHALL contain `host.yaml` and, optionally, one overlay directory per service. Entries whose name begins with `.` SHALL be ignored. Any other regular file SHALL be rejected as a legacy layout artifact. A directory whose name begins with `_` SHALL fail with a reserved name error.

#### Scenario: Stray file in host directory
- **WHEN** `hosts/h1/notes.txt` exists
- **THEN** the load fails with `legacy layout artifact: <path>/hosts/h1/notes.txt`

### Requirement: Host overlays target selected services
Each overlay directory `hosts/<host>/<svc>/` SHALL be named after a service that the host's `host.yaml` selects. An overlay for any other name SHALL fail with `validation failed: host '<host>' has overlay directory '<svc>' but host.yaml does not select that service`, followed by a hint listing the selected services.

#### Scenario: Overlay for an unselected service
- **WHEN** host `h1` selects only `alpha` and `hosts/h1/beta/` exists
- **THEN** the load fails with an error stating that `h1` has overlay directory `beta` but `host.yaml` does not select it

### Requirement: Host overlays cannot introduce base units
A host overlay SHALL contain only `quadlet/`, `systemd/` and `config/`. Its `quadlet/` and `systemd/` SHALL contain only `<unit>.<ext>.d/` drop-in directories, which follow the base drop-in shape rules. A file directly under the overlay, or directly under its `quadlet/` or `systemd/`, SHALL fail with `host overlay introduces base unit at <path> (only drop-ins and config replacements allowed)`. Other subdirectories SHALL fail as reserved names (`_` prefix) or legacy layout artifacts.

#### Scenario: Base unit in host overlay
- **WHEN** `hosts/h1/alpha/quadlet/alpha.container` exists
- **THEN** the load fails with `host overlay introduces base unit at <path>/hosts/h1/alpha/quadlet/alpha.container (only drop-ins and config replacements allowed)`

#### Scenario: File at overlay root
- **WHEN** `hosts/h1/alpha/stray.container` exists
- **THEN** the load fails with a host overlay base unit error naming that file

#### Scenario: Unknown overlay subdirectory
- **WHEN** `hosts/h1/alpha/scripts/` exists
- **THEN** the load fails with a legacy layout artifact error naming that directory

#### Scenario: Overlay drop-in in the wrong payload kind
- **WHEN** `hosts/h1/alpha/systemd/api.container.d/20-host.conf` exists
- **THEN** the load fails with a `systemd payload kind cannot accept file` error naming that directory

### Requirement: Host config overlays
A file at `hosts/<host>/<svc>/config/<rel>` SHALL deploy to `/etc/<config-root>/<rel>`, using `<svc>`'s config root. It SHALL replace the whole base file at that destination, or add a new file. Its `/etc/<root>/` SHALL already hold base config of a selected service; otherwise the load fails with `validation failed: host config override outside selected services: <destinations>`.

#### Scenario: Replace and add config files
- **WHEN** service `alpha` has `config/a.conf` and the host overlay has `config/a.conf` and `config/new.conf`
- **THEN** `/etc/alpha/a.conf` has the overlay's contents and `/etc/alpha/new.conf` is added

#### Scenario: Overlay config without a base config root
- **WHEN** service `alpha` has no `config/` and the host overlay has `config/a.conf`
- **THEN** the load fails with `validation failed: host config override outside selected services: /etc/alpha/a.conf`

### Requirement: Config destination conflicts are rejected
Two base config files from selected services with the same destination SHALL fail the load with `destination conflict at <target>: <a> and <b>`. Two host overlay config files with the same destination SHALL fail the same way. A host overlay file at a base file's destination SHALL be a replacement, not a conflict.

#### Scenario: Two services share a config root and file name
- **WHEN** services `alpha` and `beta` both declare `config-root: shared` and both contain `config/conflict.toml`
- **THEN** the load fails with `destination conflict at /etc/shared/conflict.toml` naming both source files

### Requirement: Unit names are unique across selected services
Two units with the same file name among the host's selected services SHALL fail `plan` and `apply` after loading with `validation error: duplicate unit name: <unit>` and exit status 1, before any host state is changed. Listing a service twice in `host.yaml` SHALL fail the same way when that service defines a unit.

#### Scenario: Two services define the same container
- **WHEN** selected services `alpha` and `beta` both contain `quadlet/alpha.container`
- **THEN** `core-ops plan` fails with `validation error: duplicate unit name: alpha.container` and exits 1

#### Scenario: Two services claim one mount
- **WHEN** selected services `a` and `b` both provide `systemd/srv-media.mount`, and therefore the same target path
- **THEN** planning fails with `duplicate unit name: srv-media.mount`

### Requirement: Deterministic evaluation
Repeated loads of an unchanged repository for the same host SHALL produce identical desired state. This covers unit and config contents, mount declarations and dependencies, managed config paths and roots, the revision and the requested repository and ref. Evaluation SHALL NOT modify the repository.

#### Scenario: Two loads of the same tree
- **WHEN** the same unchanged repository is loaded twice for the same host
- **THEN** both desired states are equal field by field

### Requirement: Load failures abort before planning
Any error raised while loading or evaluating the source repository SHALL abort `plan`, `apply` and `explain` before any plan is computed or any host state is changed. The command SHALL print `plan error: <message>`. With `--source-repo` it SHALL exit with status 65. In init'd mode it SHALL exit with status 1, and paths in the message refer to the temporary clone rather than the configured repository.

#### Scenario: Apply against a legacy layout
- **WHEN** `core-ops apply --source-repo <repo> --host h1` runs against a repository containing `quadlets/`
- **THEN** the command prints `plan error: legacy layout artifact: <repo>/quadlets (run scripts/migrate-legacy-source-repo.sh)`, exits with status 65 and writes no audit record or status snapshot

#### Scenario: Init'd plan against a legacy layout
- **WHEN** `core-ops plan --host h1` runs after `core-ops init` was pointed at a repository whose committed tree contains `quadlets/`
- **THEN** the command prints `plan error: legacy layout artifact: <clone>/quadlets (run scripts/migrate-legacy-source-repo.sh)` and exits with status 1

#### Scenario: Stateless run against an empty directory
- **WHEN** `core-ops plan --source-repo <dir> --host h1` runs and `<dir>` is an empty directory
- **THEN** the command exits with status 65

### Requirement: Git repository source locations
In init'd mode the source repository SHALL be a Git repository given as a local path or a Git URL (`http://`, `https://`, `ssh://`, `file://`, or scp-style `user@host:path`), cloned and checked out at the requested ref. A local path that does not exist SHALL fail with `invalid repo source: <path>`. A clone that fails SHALL fail with `git clone failed: <git stderr>`.

#### Scenario: Load from a file URL
- **WHEN** desired state is loaded from `file://<dir>` where `<dir>` is a committed source repository
- **THEN** the load succeeds and yields the repository's workloads

#### Scenario: Missing local path
- **WHEN** desired state is loaded from the local path `/does/not/exist`
- **THEN** the load fails with `invalid repo source: /does/not/exist`

### Requirement: Published example repositories
The repository SHALL publish five example source repositories under `examples/`: `01-caddy-whoami`, `02-nextcloud`, `03-immich`, `04-traefik-authelia` and `05-observability`. Each SHALL have a root `README.md`, `services/` and `hosts/example/`. Each SHALL load for host `example`, and `core-ops plan --source-repo examples/<NN-slug> --host example` SHALL exit 0 with non-empty output.

#### Scenario: Plan the first example
- **WHEN** an operator runs `core-ops plan --source-repo examples/01-caddy-whoami --host example` against an empty Quadlet directory
- **THEN** the command exits 0 with non-empty output

#### Scenario: Example units are resolved
- **WHEN** `examples/01-caddy-whoami` is loaded for host `example`
- **THEN** the desired state includes `caddy.container` and `whoami.container`

#### Scenario: Every example loads
- **WHEN** each of the five examples is loaded for host `example`
- **THEN** each load succeeds and yields that example's expected units

### Requirement: Legacy migration script
`scripts/migrate-legacy-source-repo.sh <repo>` SHALL convert a pre-016 repository to the current layout in place by moving files. It SHALL exit 64 when given the wrong number of arguments. It SHALL exit 66 when `<repo>` is not a directory or lacks `services/` or `hosts/`. It SHALL exit 65 without overwriting a file when a destination already exists or the shape is unrecognized or ambiguous. A second run SHALL change nothing.

#### Scenario: Migrated tree loads
- **WHEN** the script runs against the legacy fixture
- **THEN** it exits 0 and the result loads without errors

#### Scenario: Idempotent re-run
- **WHEN** the script runs a second time on an already migrated tree
- **THEN** the tree is unchanged

#### Scenario: Existing destination
- **WHEN** a file the script would move already exists at the destination
- **THEN** the script exits 65 with a `refusing to overwrite` message and leaves the existing file untouched

#### Scenario: Not a source repository
- **WHEN** the script runs against a directory without `services/` or `hosts/`
- **THEN** it exits 66 and changes nothing

### Requirement: Migration preserves host destinations
After migration, the set of host destination paths SHALL equal the set before migration. When a legacy service's config lived under `/etc/<root>/` with `<root>` different from the service identifier, the script SHALL write a `service.yaml` that declares `config-root: <root>`.

#### Scenario: Destination set is preserved
- **WHEN** the legacy fixture is migrated and loaded
- **THEN** its destination paths equal the fixture's expected destination list

#### Scenario: Variant config root gets a manifest
- **WHEN** a legacy service `traefik-dnschallenge` stores config under `config/etc/traefik/`
- **THEN** the migrated service has `service.yaml` with `config-root: traefik`

### Requirement: Template stems by unit kind
The loader SHALL accept a unit file whose stem ends in `@` only with the extension `.container`, `.volume`, `.network`, `.service`, `.socket`, `.timer`, `.path` or `.target`. Such a file with the extension `.pod`, `.mount` or `.automount`, in a service or a host overlay, SHALL fail the load with `template unit not supported: <path>`. Drop-ins for an accepted template SHALL follow the same rules as for any unit of its kind.

#### Scenario: Template container with a drop-in
- **WHEN** `services/build/quadlet/site-build@.container` and `services/build/quadlet/site-build@.container.d/10-env.conf` exist
- **THEN** the desired state contains `site-build@.container` with the drop-in merged into it

#### Scenario: Template timer
- **WHEN** `services/backup/systemd/backup@.timer` exists
- **THEN** the desired state contains `backup@.timer`

#### Scenario: Template volume
- **WHEN** `services/build/quadlet/cache@.volume` exists
- **THEN** the desired state contains `cache@.volume`

#### Scenario: Template pod rejected
- **WHEN** `services/build/quadlet/grp@.pod` exists
- **THEN** the load fails with `template unit not supported: <path>/quadlet/grp@.pod`

#### Scenario: Template native service
- **WHEN** `services/backup/systemd/backup@.service` exists
- **THEN** the desired state contains `backup@.service`

### Requirement: Quadlet instance files are limited to containers
A `.volume`, `.network` or `.pod` file whose stem contains `@` anywhere other than as its last character, in a service or a host overlay, SHALL fail the load with `template instance file not supported: <path>`. A `.container` file with text after the `@`, such as `site-build@main.container`, SHALL load as an ordinary container.

#### Scenario: Volume instance file rejected
- **WHEN** `services/build/quadlet/cache@main.volume` exists
- **THEN** the load fails with `template instance file not supported: <path>/quadlet/cache@main.volume`

#### Scenario: Container instance file accepted
- **WHEN** `services/build/quadlet/site-build@main.container` exists
- **THEN** the desired state contains `site-build@main.container`

### Requirement: Runtime unit names are unique across selected services
Two desired artifacts whose runtime units, or template units, have the same name SHALL fail `plan` and `apply` after loading with `validation error: runtime unit conflict: <unit> (<a>, <b>)` and exit status 1, before any host state is changed. Runtime and template unit names follow quadlet-artifacts/Runtime unit names.

#### Scenario: Template volume and container share a unit name
- **WHEN** the selected services contain `cache@.volume` and `cache-volume@.container`
- **THEN** `core-ops plan` fails with `validation error: runtime unit conflict: cache-volume@.service (cache-volume@.container, cache@.volume)` and exits 1

#### Scenario: Volume and container share a unit name
- **WHEN** the selected services contain `data.volume` and `data-volume.container`
- **THEN** `core-ops plan` fails with `validation error: runtime unit conflict: data-volume.service (data-volume.container, data.volume)` and exits 1

#### Scenario: Native service and container share a unit name
- **WHEN** the selected services contain `systemd/app.service` and `quadlet/app.container`
- **THEN** `core-ops plan` fails with `validation error: runtime unit conflict: app.service (app.container, app.service)` and exits 1
