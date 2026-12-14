# Design

## Context

See proposal.md (Why). PR #33 (`018-adoption-readiness`) holds the earlier attempt; its README ordering, diagram, plain-language introduction and demo recording carry over, its Spec Kit artifacts and v2.2 release bookkeeping do not.

## Decisions

### D1. Order by operator questions
Introduction with demo, `## How it works`, why, non-goals, examples, `## Quick start`, then reference sections (templates, Quadlet directory ownership), then trust and release model, authorship, audience, license. Reference material that only matters once CoreOps is installed comes after installation.

### D2. Fold credibility, trust and release into one section
Badges are most useful at the top, so they move under the tagline. The artifact table, trust story and release model all answer "why should I trust a published build", so they share `## Trust and release model`. `credibility_location` follows the new anchor.

### D3. Record the demo on a disposable guest
Apply starts containers and writes under `/etc`, so the demo runs on a retained verification guest over SSH, never on the operator's machine. The cast is the source of truth; the GIF is rendered from it with `agg`, because GitHub cannot embed a cast. `docs/record-demo.sh` makes re-recording one command after output changes.

## Verification

Host behavior is unchanged, so no VM scenario is added (constitution §10 exemption). The README tests under `tests/integration/test_distribution_*.rs` check the new headings and content.
