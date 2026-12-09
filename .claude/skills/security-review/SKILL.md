---
name: security-review
description: Use before the last commit of every set of tasks (close-task-set runs it, beside the code review), and whenever a change touches input from outside, authentication, permissions, secrets, files, queries, shell commands, dependencies, CI or model output. Reviews the security of the change by the method of security-audit - a finding needs a crossed trust boundary and a concrete result, and an agent that did not find it tries to disprove it - and prevails over every other review on security.
---

<!-- Adapted from security-audit by Cloudflare, Inc. (https://github.com/cloudflare/security-audit-skill),
     MIT licence: see LICENSE.txt. The guidance mode of that skill,
     run at a moment of the kit's process instead of on a request. -->

# Review the security of a change

The guidance mode of [security-audit](../security-audit/SKILL.md) on one
change, run by `close-task-set` next to the code review. On security it
prevails over [docs/review.md](../../../docs/review.md) and any other
review: what this skill rejects is not a finding. Writes no audit files.

## 1. Find the boundaries the change touches

Read the whole change against the main branch (`git diff main...HEAD`
plus what is uncommitted), then the code it reaches. List each trust
boundary it touches: input from users, the network, files or a model;
authentication and permissions; data of one user or tenant seen by
another; secrets; queries, shell commands, paths and templates; parsers;
dependencies, CI and releases; anything that spends a shared or paid
resource. **None touched:** say "no trust boundary touched" in the report
and stop here.

## 2. Hunt, with the skill's rules

Read the "Core principles" and "Universal execution safety" of
`security-audit/SKILL.md`, and the classes of `ATTACK-CLASSES.md` that
fit what step 1 found. Open a companion file only when its "When to use
this file" matches a boundary of the change (web and auth, client side,
AI and LLM, cloud, supply chain, protocols, data isolation, resource
exhaustion, desktop and mobile, memory safety). Follow each candidate from
the input to the effect. Run no code of the project outside a sandbox
that meets that section; without one, read the source only.

## 3. Try to disprove each candidate

Give every candidate to a fresh subagent that did not find it, with the
candidate, its trace and the rules of step 2, and ask it to disprove it.
Without subagents, do it in a new pass that rereads the source from the
entry point, and report that it was not independent. Each candidate is:

- **confirmed**: the path holds and the result was shown. Give it a
  severity by the anchors of the skill (critical, high, medium, low,
  info), never above the impact shown.
- **needs validation**: the path holds in the source, but a fact outside
  it decides (a proxy, a host setting). Name that fact and how to check
  it. No severity.
- **rejected**: dropped. A missing best practice with no reachable attack
  is a hardening note in the report.

## 4. Act, and record

As [docs/security](../../../docs/security/README.md) says:

- **critical or high**: fix it in this change, with a test that fails first.
- **medium or low**: fix it now, or a backlog row for a named phase
  (`defer-work`).
- **needs validation**: a backlog row, and ask the owner for the fact.
- Register each confirmed or needs-validation finding with
  `python3 scripts/security.py add` (`--fixed <pull request>` when this
  change fixes it, `--backlog B-nnn` otherwise). The register, the commit
  messages and the pull request name a finding by its id, class and
  folder only; how to exploit it goes to the owner in the report.

The report gives the boundaries checked, each finding with its id and
severity, and what was not checked.
