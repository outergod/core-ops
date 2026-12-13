# Design

## Context

See proposal.md (Why). `apply_service_mount_dependencies` in `src/core/unit.rs` appends the block after drop-ins are merged into the evaluated artifact, so the block ends up in the deployed Quadlet file. Quadlet copies `[Unit]` verbatim into the generated service. Reference detection (`mount_ids_for_evaluated_artifacts` in `src/core/evaluate.rs`) matches `RequiresMountsFor=`, `After=` and `Requires=` line by line without looking at the section. Deployed artifacts are compared by content, so changing the rendering changes every mount consumer's desired contents.

## Goals / Non-Goals

**Goals:**
- systemd applies the generated path dependency, and reloads no longer log a warning per consumer.

**Non-Goals:**
- **Which artifacts get the block.** Propagation to every `.container` and `.pod` of a referencing service stays as specified.
- **Rewriting author content.** A source repository that itself writes `RequiresMountsFor=` under `[Service]` keeps that line; core-ops neither moves nor rejects it. It still counts as a mount reference.
- **Avoiding the one-time restart** (see D2).

## Decisions

### D1. One `[Unit]` section for all three directives
Render `# mount-dependencies: core-ops`, then `[Unit]`, then `RequiresMountsFor=`, `After=` and `Requires=` in that order, each only when non-empty. If none is non-empty, emit no section header.
- *Alternative*: keep two sections and only rename `[Service]` to `[Unit]`. Rejected: two consecutive `[Unit]` headers are legal but needless noise in every deployed file.
- *Alternative*: write the dependencies into a Quadlet drop-in (`<name>.container.d/`) instead of appending. Rejected: core-ops treats drop-ins as source-repository content, and a generated drop-in would add a new artifact kind with its own lifecycle and removal path, for no behavioural gain.

### D2. Accept one consumer restart on upgrade
After upgrading, each consumer's desired contents differ from what is deployed, so the first apply classifies it `update` and restarts it. This is the normal path for a content change; it is announced in the release note.
- *Alternative*: compare consumers with the generated block normalised so old and new renderings count as equal. Rejected: a special case in drift detection for one release, which would also hide the still-broken deployed file until the next unrelated change.

### D3. Keep reference detection section-agnostic
No change to detection. Both old deployed files and author content with `[Service] RequiresMountsFor=` keep resolving to the same mount references, so upgrade and rollback plans stay stable. A test pins this.

## Risks / Trade-offs

- [Every mount consumer restarts once on the first apply after upgrading] → Expected (D2), stated in the release note. Restarts follow the existing ordering: mounts are active before consumers start.
- [systemd now enforces a dependency it used to ignore: a consumer whose path is below an unmanaged mount gets an implicit dependency on that mount too] → That is what `RequiresMountsFor=` means and what authors asked for. `After=`/`Requires=` on managed units are unchanged.
- [Rollback to an older core-ops re-renders `[Service]`] → Same one-time restart in the other direction, and the warning returns. No data or state is affected.

## Constitution Check

- **2 Declarative state is truth**: the deployed unit now means what the generated block says.
- **4 Explicit effects and failure**: removes a silently ignored directive.
- **5 Idempotence**: after the one update, repeated applies of the same revision stay no-op.
- **9 Conservative public evolution**: no CLI, file format or source-repository contract changes. The rendered block is core-ops output, not author input. Patch.
