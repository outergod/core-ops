# skill-install Specification

## Purpose

Defines the `core-ops skill` subcommand. It installs or prints the `core-ops-source-repo` agent skill bundle that is embedded in the binary and teaches authors the source repository layout.

## Requirements

### Requirement: Skill subcommand
The `core-ops` binary SHALL provide a top-level `skill` subcommand with one operation, `install`. `core-ops skill install` SHALL accept two optional flags, `--global` and `--print`, and no positional arguments. `core-ops skill` without an operation, or `skill install` with a positional argument, SHALL fail as a usage error with exit status 2 and write nothing.

#### Scenario: Help lists the install operation
- **WHEN** an operator runs `core-ops skill --help`
- **THEN** the output lists `install` as the available command

#### Scenario: Missing operation
- **WHEN** an operator runs `core-ops skill`
- **THEN** the command prints usage listing `install` and exits 2

#### Scenario: Unexpected positional argument
- **WHEN** an operator runs `core-ops skill install foo`
- **THEN** the command fails with `unexpected argument 'foo' found` and exits 2

### Requirement: Default install destination
With no flags, `core-ops skill install` SHALL write the bundle to `<cwd>/.agents/skills/core-ops-source-repo/`, creating missing directories. It SHALL write each bundle entry at its relative path there and exit 0.

#### Scenario: Install into the working directory
- **WHEN** an operator runs `core-ops skill install` in an empty directory
- **THEN** `.agents/skills/core-ops-source-repo/SKILL.md` exists there with the embedded bundle's bytes and the command exits 0

### Requirement: Global install destination
`core-ops skill install --global` SHALL write the bundle to `$HOME/.agents/skills/core-ops-source-repo/` rather than under the working directory. When `HOME` is not set, the command SHALL fail with `HOME is not set; --global requires a resolvable home directory` and exit 1.

#### Scenario: Install under HOME
- **WHEN** an operator runs `core-ops skill install --global` with `HOME` set to a temporary directory
- **THEN** `$HOME/.agents/skills/core-ops-source-repo/SKILL.md` exists and the working directory contains no `.agents/skills/core-ops-source-repo/`

#### Scenario: HOME unset
- **WHEN** an operator runs `core-ops skill install --global` with `HOME` unset
- **THEN** the command fails with `HOME is not set; --global requires a resolvable home directory` and exits 1

### Requirement: Print mode
`core-ops skill install --print` SHALL write the bundle to standard output and SHALL NOT write to the filesystem. Entries SHALL appear in lexicographic order of relative path. Each entry SHALL be a header line `==> <relative-path> <==`, then the entry's bytes, unchanged. The output SHALL be identical across runs of the same binary.

#### Scenario: Print the bundle
- **WHEN** an operator runs `core-ops skill install --print` in an empty directory
- **THEN** standard output starts with `==> SKILL.md <==` followed by the bytes of `SKILL.md`, and no `.agents/` directory is created

### Requirement: Global and print are mutually exclusive
`--global` and `--print` SHALL NOT be combined. Passing both SHALL be rejected as an argument conflict: the command exits 2, writes nothing and prints `the argument '<first>' cannot be used with '<second>'`, naming the two flags in the order given.

#### Scenario: Both flags given
- **WHEN** an operator runs `core-ops skill install --global --print`
- **THEN** the command prints `the argument '--global' cannot be used with '--print'`, exits 2 and writes nothing

### Requirement: Bundle is identical across modes
The default, `--global` and `--print` modes SHALL emit byte-identical `SKILL.md` content.

#### Scenario: Compare modes
- **WHEN** the bundle is installed with the default mode, installed with `--global`, and printed with `--print`
- **THEN** both installed `SKILL.md` files and the printed `SKILL.md` payload are byte-identical

### Requirement: Reinstall is idempotent
When a bundle entry already exists at the destination with byte-identical content, `core-ops skill install` SHALL leave the file unmodified and exit 0.

#### Scenario: Install twice
- **WHEN** an operator runs `core-ops skill install` twice in the same directory
- **THEN** both runs exit 0 and `SKILL.md` is byte-identical after the second run

### Requirement: Changed installed files are not overwritten
When a bundle entry already exists at the destination with different content, `core-ops skill install` SHALL NOT overwrite it. It SHALL fail with `skill bundle entry at <path> differs from the embedded bundle; remove or back up the existing file and re-run` and exit 1.

#### Scenario: Locally edited SKILL.md
- **WHEN** an installed `SKILL.md` has been edited and `core-ops skill install` runs again in the same directory
- **THEN** the command exits 1 with the `differs from the embedded bundle` error and the edited file is unchanged

### Requirement: Install failures are reported
When the destination cannot be created or written, `core-ops skill install` SHALL fail with an error that names the path and the underlying I/O error, and exit 1.

#### Scenario: Unwritable destination
- **WHEN** an operator runs `core-ops skill install` in a directory where `.agents/` cannot be created
- **THEN** the command exits 1 with an error naming the skill destination it was creating

### Requirement: Vendor-neutral skill paths
`core-ops skill install` SHALL write only under `.agents/skills/core-ops-source-repo/`, following the agentskills.io convention. It SHALL NOT write to vendor-specific agent directories such as `.claude/skills/`.

#### Scenario: Global install avoids vendor paths
- **WHEN** an operator runs `core-ops skill install --global` with a fresh temporary `HOME`
- **THEN** `$HOME/.agents/skills/core-ops-source-repo/` exists and `$HOME/.claude/skills/` does not

### Requirement: Skill install is independent of controller state
`core-ops skill install` SHALL succeed in any directory, including one that is not a source repository. It SHALL NOT read or write controller state, and it SHALL write nothing outside the skill destination. `core-ops init` SHALL NOT install or modify the skill bundle.

#### Scenario: Install outside a source repository
- **WHEN** an operator runs `core-ops skill install` in a directory without `services/`, `hosts/` or `.specify/`
- **THEN** the command exits 0 and creates no `services`, `hosts`, `.specify` or `status.json` entry there

### Requirement: Embedded bundle contents
The bundle SHALL be embedded in the binary at build time and SHALL contain one entry, `SKILL.md`. Its front matter SHALL declare `name: core-ops-source-repo` and `layout-version: "1"`. Its body SHALL cover the repository shape, identifier rules, `service.yaml`, `host.yaml`, the payload-kind dispatch table, host overlays, drop-ins, validation rules, legacy artifacts and four walk-throughs.

#### Scenario: Installed bundle names its walk-throughs
- **WHEN** the bundle is installed with the default mode
- **THEN** `SKILL.md` contains `name: core-ops-source-repo` and the walk-through names `01-minimal-single-service`, `02-variant-config-root`, `03-multi-unit-with-dropins` and `04-host-overlay`
