## MODIFIED Requirements

### Requirement: VM-backed execution by default
`core-ops-verify run` SHALL execute scenarios against a disposable libvirt/QEMU guest booted from a copy-on-write overlay of the configured base image, with an Ignition config rendered from a Butane template by the `butane` tool. The rendered config SHALL disable Zincati automatic updates. A hidden `--synthetic` flag SHALL switch to an internal non-VM boundary that simulates guest commands; it exists only for automated tests and is not shown in help.

#### Scenario: Default run provisions a VM
- **WHEN** `core-ops-verify run --scenario <file>` runs without `--synthetic`
- **THEN** the harness creates an overlay volume, installs the domain with `virt-install`, and runs steps over SSH against that guest

#### Scenario: Guest does not apply OS updates
- **WHEN** a newer Fedora CoreOS release is available while a scenario runs
- **THEN** the guest's Zincati does not stage or apply it, and the guest is not rebooted

#### Scenario: Synthetic flag is hidden
- **WHEN** an operator runs `core-ops-verify run --help`
- **THEN** `--synthetic` is not listed

## ADDED Requirements

### Requirement: Guest command output does not stall steps
The harness SHALL read a guest command's stdout and stderr while the command runs, so the amount of output does not delay the step's completion. A command that does not exit SHALL still be killed at its timeout.

#### Scenario: Large output
- **WHEN** a `guest_command` step prints 1 MiB and exits `0` within its timeout
- **THEN** the step passes and its full stdout is recorded
