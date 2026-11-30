## REMOVED Requirements

### Requirement: No unit enable or disable
**Reason**: Native units with an `[Install]` section must be enabled to come back after a reboot (field report point 3).
**Migration**: Replaced by unit-activation "Native unit enable and disable lifecycle", "Enablement verification" and "Enablement recovery". Hosts need no action: the first apply after the upgrade enables installable native units as runtime recovery.
