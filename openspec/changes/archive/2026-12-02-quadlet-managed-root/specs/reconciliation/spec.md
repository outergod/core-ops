## MODIFIED Requirements

### Requirement: Managed ownership scope
Observed state SHALL contain only managed artifacts: the unit files each artifact kind owns, as defined by quadlet-artifacts and mount-management, and the files under managed config roots. Only observed artifacts SHALL be planned for removal; a plan SHALL never stop, rewrite or remove any other host file, except a file adopted or removed as a leftover of an earlier release (quadlet-artifacts/Adoption of top-level files, Leftovers of earlier releases).

#### Scenario: Foreign host file
- **WHEN** a host file is neither an owned unit file of any artifact kind nor under a managed config root, and is neither adopted nor a recorded leftover
- **THEN** it is not observed and no plan action targets it
