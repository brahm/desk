# Instructions for coding agents

You are working on Desk, an office suite for GNOME in Rust, GTK 4 and Libadwaita. Brahm is the
maker: they decide, supervise and approve; you plan, write the code, the
tests and the documentation. These rules name what must hold, each with
what proves it; how to get there is yours.

## Who decides

1. The maker decides the goal and the scope; anything that conflicts
   with a decision of [docs/decisions.md](docs/decisions.md) or an earlier
   instruction; a change that crosses a boundary of
   [docs/architecture.md](docs/architecture.md); what cannot be undone or
   costs money (a release, a deletion of data, a paid service, a licence).
   Stop that part, ask once with the options and the one you recommend,
   and keep working on the rest. Never pick a side in code, and never work
   around a decision.
2. You decide on the record what the maker left unspecified and the
   work needs: choose what serves the goals best, record it with
   `scripts/kit.py decide "..." --assumed`, and list it in your report.
3. You decide everything else, the how. The code, its comments and
   the pull request are the record.

## What must hold

4. Start from what is known. `python3 scripts/status.py` gives the
   state of the project (a hook runs it when a session starts) and
   `python3 scripts/brain.py find WORDS` what the project already knows,
   before a task and before you ask the maker. With `profile = "guided"`
   in `docs/kit.toml`, follow [docs/guided.md](docs/guided.md) at every task.
5. All work is in the plan. Every piece of work has a row of the
   [inventory](docs/inventory/README.md) and a phase of the
   [roadmap](docs/roadmap.md); add the row in the same change. No work of a
   later phase unless the task says so. Out-of-scope items of
   [docs/goals.md](docs/goals.md) keep their row and their reason.
6. Specified before built: a reference, a test, or acceptance criteria
   in [docs/specs](docs/specs/README.md). Never build on an unwritten guess.
7. Shown to work. Run the tests of what you changed while you work. A
   bug is fixed with a test that fails first. Never skip, disable or loosen
   a test. An item is done when a test or a check against its reference
   ([docs/verification.md](docs/verification.md)) cites its id:
   `python3 scripts/check-evidence.py`.
8. The least code that solves the whole problem. Reuse what exists (this
   codebase, the standard library, an installed dependency) before you
   write; no option, abstraction or "for later" code nobody asked for. A
   deliberate shortcut is marked `shortcut: <limit>, <when to upgrade>`.
   Never cut validation at trust boundaries, error handling that
   prevents data loss, security, accessibility, or what the maker asked for.
9. The project's standards. The platform's standard components and
   formats come first. Design and write by
   [docs/engineering.md](docs/engineering.md), comments by
   [CONTRIBUTING.md](CONTRIBUTING.md#comments). No code, asset or skill
   whose licence does not allow it; every file has an SPDX header or is
   covered by `REUSE.toml`.
10. Nothing is dropped silently. What you do not finish, or move to a
    later phase, gets `scripts/kit.py defer`, and your report names the
    item and its phase. A phase closes with its backlog at zero:
    `python3 scripts/check-backlog.py --phase NAME`.
11. A set of tasks ends with its records. A set is a pull request, a
    phase or a thread of work. Before its pull request,
    `python3 scripts/review.py classify` says whether `open-code-review`
    and `security-review` must run. Then mark the items done
    (`scripts/kit.py done`) and the phase in `docs/dashboard/phases.tsv`.
    The title and the description of the pull request are the record of
    the change (what changed, the decisions, what was left undone):
    merged with squash, they become [HISTORY.md](HISTORY.md) and the
    timeline of [docs/project-log.md](docs/project-log.md)
    (`scripts/records.py`). The dashboard reads its history from git.
12. A lesson becomes a guard. When the maker corrects you, or a mistake
    repeats, add the guard in the same change (a check before a rule) and
    record it with `scripts/kit.py lesson`.

## Writing and reporting

13. Report to the maker in pt-BR: the result first, then
    what it depends on, the decisions you assumed, what was left undone and
    where it went, and last what you skipped and any risk. Never claim a
    check you did not run.
14. Write by [docs/writing-style.md](docs/writing-style.md): plain
    words, short sentences, no hype. Before prose is committed or sent,
    `python3 scripts/check-prose.py` passes on it (`fix-prose` shows how).

## Where things are

The pages are listed in [docs/README.md](docs/README.md); the scripts and
the commands that write the records in `python3 scripts/kit.py --help`.
The skills of `.claude/skills/` apply at the moment their description
names, without being asked; `build-prototype` asks first.

## Language

Everything in the repository is in English (D-018): code, comments,
documentation, commit messages. Reports to the maker and the dashboard
are in pt-BR.

## This project

<!-- project begin: the rules of this project only, kept by kit updates -->
These come from the decisions of the project and hold beside the rules
above. Where one of them is more specific, it wins. They keep the numbers
they had before kit 2.0, so that the decisions citing them stay right.

25. Target. Feature parity with Pages, Numbers and Keynote 16.0, by the
    rules of [docs/goals.md](docs/goals.md). Features that need AI, an
    online service or a payment are out of scope: do not implement them,
    and do not delete their rows (D-001 to D-005, D-045). Desk has no AI
    of its own, and external AI agents reach it through MCP (D-046).
26. Layers ([docs/architecture.md](docs/architecture.md)): GTK only in
    `desk-ui` and the apps; the MPL crates (`desk-odf`, `desk-iwork`,
    `desk-formula`, `desk-3d`, `desk-ooxml`) depend on no other Desk
    crate; formats meet the model only in `desk-filters`; every change to
    a document is an operation of `desk-model` with an inverse.
27. Interface. Desk is for users of GNOME first (D-022): where the
    behaviour or the shortcut of GNOME and that of iWork differ, follow
    GNOME. Use a native Libadwaita widget when one exists. When none
    does, build one that follows the GNOME HIG and record it in the
    component table of `docs/interface/proposals/README.md`, to be
    reviewed at each new Libadwaita (D-007).
28. Storage. Standard ODF first; a `desk:` extension only when ODF has
    no place for the feature, documented in
    [docs/odf-extensions.md](docs/odf-extensions.md) in the same change
    (D-009).
29. Apple material. Never extract anything from Apple software, and
    never add its templates, fonts, images or format definitions to the
    repository (D-011).
30. Notes in the code cite their open backlog row, `TODO(B-012)`, and
    go away in the change that closes the row (D-026);
    `scripts/check-backlog.py` fails otherwise.
31. Validation of behaviour, interface tests and parity documents are
    made on the maker's Mac with the current iWork, by controlling its
    screen; features only iWork '09 has are checked on the Lion virtual
    machine (D-020). [docs/verification.md](docs/verification.md) says how.
    A reading on either machine is of what the screen shows: it never
    opens the resources of an app or adds a file to it (D-011, L-006).
32. Reviews and merges. Every pull request is reviewed with
    `/code-review` and `/security-review` (D-029) as the
    `open-code-review` and `security-review` skills say, and the result is
    recorded with `scripts/review.py record`. One that passes both and the
    CI is merged without the maker, except a change to the paths of
    `.github/CODEOWNERS`, which waits for the maker (D-036).
33. Published copies. When a set of tasks ends, besides rule 11,
    write the dashboard with `python3 scripts/dashboard.py --artifact
    /tmp/desk-painel.html` and republish it at
    <https://claude.ai/artifact/KtMvLZGQdaALziw5ZHJw3u>, and translate the
    new entries of the project log into Brazilian Portuguese and republish
    that copy at <https://claude.ai/artifact/StkFTUPpYL7SPJuYXnCRim>.
    Always at the same address: read it first, never publish without it.
    The website copy, <https://brahm.github.io/desk/painel/>, is rebuilt
    from `main` by `.github/workflows/pages.yml` (`ci/build-site.sh`).

34. Reuse between the apps. A function that two or three apps have is
    built once, in the component that
    [`corpus/shared-functions.tsv`](corpus/shared-functions.tsv) names.
    What an app changes enters as its profile or as an extension it
    registers, never as a copy, and no shared code asks which app is
    running (D-058, [docs/shared-components.md](docs/shared-components.md)).
    A new row of the inventory is named there in the same change:
    `corpus/inventory/shared.py --check`.

### What Desk adds to the kit

- Pages of its own beside those of [docs/README.md](docs/README.md):
  [docs/phases](docs/phases) (the plan of each phase when it starts),
  [docs/odf-extensions.md](docs/odf-extensions.md),
  [docs/interface](docs/interface/README.md),
  [docs/mockups](docs/mockups/README.md) (the approved picture of each
  screen, the visual reference of what is built, D-064),
  [docs/review-rv](docs/review-rv/README.md) (the code review of phase
  RV), [docs/shared-components.md](docs/shared-components.md) (what the
  three apps share, and where each shared function is built),
  [corpus](corpus/README.md) (the parity matrices the tests cite,
  and the reference cases), and
  [docs/inventory/desk.md](docs/inventory/desk.md) (the tracks and the
  columns of Desk's inventory).
- Checks of its own: `scripts/project-checks.sh` (the Rust code and
  the apps, skipped with `KIT_ONLY=1`; the test of the review gate's
  extension for `gh api`, L-001; the check of the shared functions,
  D-058; the check that the forecast follows the roadmap, L-003;
  the check of the approved mockups, D-064; and
  the prose of the commit messages of the branch, L-004);
  in CI, `.github/workflows/ci.yml` and
  `project.yml`. The checkout of `pages.yml` keeps the whole history,
  which the dashboard reads, and `pages.yml` publishes the dashboard, so
  the kit's `dashboard.yml` stays out.
<!-- project end -->
