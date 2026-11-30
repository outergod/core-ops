# Design

## Context

- The deterministic plan (`plan_deterministic_reconciliation_with_runtime` in `src/core/planner.rs`) reclassifies a `no_op` object as `restart` when `restart_trigger_dependency` finds a dependency classified create, update, replace or restart. Dependencies come from `Sockets=`, `After=`, `Requires=`, `Wants=` and friends (reconciliation "Dependency graph from unit directives"), so a socket-activated container depends on its socket.
- Apply derives `restarted` from the plan entry and verification, not from executed steps (operator-output "Restarted state derivation"). A planned restart that never runs is therefore still reported.
- The executable plan never restarts a socket's dependents for a socket change. quadlet-artifacts "Socket start and restart sequence" stops and starts only the service the socket activates, and only when it was active. That step is reported on the socket entry as `activated_service`.

## Goals / Non-Goals

**Goals:**
- For a created or changed socket, the plan entries of its dependents match what the executable plan does to them.

**Non-Goals:**
- The general stopped-consumer disagreement for config changes (reconciliation baseline D22, operator-output D17).
- Changing the dependency graph itself. Ordering, the `requires` tree and blocked classification still see the socket edge.

## Decisions

### D1. Exclude every socket dependency, not just the activating socket
A dependency that is a socket unit (quadlet type `socket` in the desired snapshot) is never a restart trigger, whatever service the socket activates. The object id alone does not identify a socket: a managed config path such as `/etc/app/listener.socket` ends in `.socket` too and must still trigger restarts.
- *Why*: the executable plan restarts no socket dependent at all: not the activated service (that gets stop/start on the socket entry) and not a unit that merely orders `After=` the socket. Excluding only the activating socket would keep a phantom restart for every other dependent.
- *Alternative*: exclude only the socket whose resolved `Service=` names the dependent's runtime unit. Rejected because it leaves the phantom restart for non-activated dependents, and it would need `Service=` resolution over normalized snapshots (contents of the socket and its drop-ins) in the deterministic planner.

### D2. Skip the edge in the restart rule, keep it in the graph
`restart_trigger_dependency` ignores socket dependencies. The edges stay in the graph and in `dependency_context`.
- *Why*: ordering, the plan's `requires` tree and blocked classification (a missing socket still blocks its consumer) must not change.
- *Alternative*: drop socket references when building dependency refs. Rejected because it changes ordering, blocked classification and the rendered dependency tree.

### D3. State the rule in quadlet-artifacts, not reconciliation
The rule is an ADDED requirement, quadlet-artifacts "Socket changes restart no dependents", which names reconciliation "Dependency-driven restart classification" as the rule it excepts.
- *Why*: that requirement's description is at 498 of 500 characters, and `openspec validate --strict` fails main specs over the limit. A MODIFIED block must not be trimmed to fit. socket-restart-sequence placed "Socket restart ordering" in quadlet-artifacts for the same reason.
- *Alternative*: MODIFIED reconciliation requirement with "a dependency other than a socket". Rejected because it reaches 518 characters.

### D4. Propagation stops at the socket
A dependent that stays `no_op` triggers nothing downstream, so a chain through a socket's consumer stops there. A dependent with another changed dependency (for example a config file) is still `restart`, and its reason names that dependency, because the rule takes the first qualifying dependency in `dependency_context` order once sockets are skipped.

## Risks / Trade-offs

- [A unit that really should restart when a socket it orders after changes] → None exists in the executable plan today. If one is needed, it belongs in the executable plan first, and the plan rule follows it.
- [Plan JSON `action` changes from `restart` to `no_op` for affected entries] → It corrects a misreport. No field is added or removed, so `patch`.

## Migration Plan

No state, file-format or CLI change. The next plan after upgrade simply stops listing the phantom restart.

## Constitution Check

- **3 Simplicity**: one filter in an existing rule. No new type or abstraction.
- **7 Observability**: plan and apply stop reporting a restart that never runs; `activated_service` remains the record of what happens to the service.
- **10 Tests define the contract**: unit and plan tests plus assertions added to the two existing `accepted-socket-restart-*` VM scenarios.
- **13 Release governance and intent**: `Intent: patch`, a reporting fix with no contract change.
