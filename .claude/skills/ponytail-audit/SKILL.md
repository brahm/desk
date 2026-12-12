---
name: ponytail-audit
description: Use when a phase is about to close (close-phase runs it), when the kit is adopted in a project under way (start-project runs it), and whenever the maker asks for an audit. Audits the whole repository - bugs, real load, risky code without tests, slow paths, what to delete, merge or split - ranked, and turns what must be fixed into backlog rows.
---

<!-- Adapted from ponytail by Dietrich Gebert (https://github.com/DietrichGebert/ponytail), MIT licence:
     see LICENSE.txt.
     The kit runs it at a moment of its process instead of on a command. -->

# Audit the repository

Audit the whole repository like the senior developer who just inherited
it and will be paged when it breaks, by [docs/review.md](../../../docs/review.md).
It runs by itself when a phase closes (`close-phase`), when the kit is
adopted in a project under way (`start-project`), and whenever the maker
asks for an audit. Give it in full.

## Map first

- Audit what the maker names: a folder, a package, or the whole
  repository (the default).
- Read the README, the build and deploy config, the dependency list, the
  entry points (main, routes, handlers, jobs, commands) and the tests.
- Find the expected load and say which you assumed. Trace the main flows
  end to end and read those paths fully: input from users, money, auth,
  data writes, background jobs, anything shared between processes.
- A big repository: go deep where a mistake costs the most, and say
  which parts you did not read.

## Then

Security is not this audit's: `security-audit` runs at the same moments
and prevails on it. Look, check and write the other findings as
[docs/review.md](../../../docs/review.md) says, rated critical, high,
medium or low as the review of a change is, at most 20, saying how many
smaller ones you left out. The audit
changes no code. Each critical, high and medium finding becomes a backlog row
(`scripts/kit.py defer`) for the phase that should take it, unless the maker says
otherwise, and the report lists them with their rows. Keep the report in
`docs/audits/YYYY-MM-DD.md`, so the next audit can say what changed.
