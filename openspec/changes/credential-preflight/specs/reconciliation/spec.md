## MODIFIED Requirements

### Requirement: Deterministic action classification
Each desired object SHALL be classified: blocked when one of its dependencies is not in the desired snapshot or a credential it references is missing (Credential pre-flight); create when it is absent from observed state; update when the observed object differs; recover when they are equal but runtime verification failed; otherwise no_op. Classification SHALL depend only on desired versus observed state. The baseline SHALL affect drift records, reasons and semantic diffs, never the class.

#### Scenario: Mixed classifications
- **WHEN** one object differs on the host, one is missing, one depends on an undeclared object and one is observed but not desired
- **THEN** they are classified update, create, blocked and delete respectively

#### Scenario: Runtime-only failure
- **WHEN** an object's files match desired state but its unit failed runtime verification
- **THEN** the object is classified recover and the reason starts with `runtime reconciliation required:`

#### Scenario: Missing credential
- **WHEN** `app.container` declares `LoadCredentialEncrypted=env:/etc/credstore.encrypted/app.env` and that file does not exist
- **THEN** `app.container` is classified blocked with the cause `missing credential: /etc/credstore.encrypted/app.env`

## ADDED Requirements

### Requirement: Credential pre-flight
Observation SHALL record, for each desired `.container`, `.pod` and native `.service`, whether every credential it references exists: each absolute path in `LoadCredential=` or `LoadCredentialEncrypted=` must exist as a file or directory, and each `Secret=` name in a `.container` must exist as a podman secret. A missing podman secret blocks with the cause `missing podman secret: <name>`. A check that cannot run SHALL add the note `credential not checked: <reason>` and SHALL NOT block.

#### Scenario: Missing podman secret
- **WHEN** `db.container` declares `Secret=db-password,type=env,target=POSTGRES_PASSWORD` and no podman secret `db-password` exists
- **THEN** `db.container` is classified blocked with the cause `missing podman secret: db-password`

#### Scenario: Unreadable credential store
- **WHEN** `core-ops plan` runs without permission to inspect `/etc/credstore.encrypted` and a unit references a path in it
- **THEN** the unit keeps its classification and carries the note `credential not checked: permission denied`

#### Scenario: Name without a path
- **WHEN** a unit declares `LoadCredentialEncrypted=token`
- **THEN** no credential check is made for it

### Requirement: Missing credentials stop apply
When the plan has an entry blocked by a missing credential or podman secret, `core-ops apply` and `core-ops agent` SHALL fail before any mutation with `blocked: missing credential <path-or-name> for <unit>`, even when that unit is otherwise unchanged.

#### Scenario: Unrelated change and a missing credential
- **WHEN** `web.container` changed and the unchanged, running `app.container` references a missing credential
- **THEN** apply fails with `blocked: missing credential /etc/credstore.encrypted/app.env for app.container`, `web.container` is not written, and the run status is blocked
