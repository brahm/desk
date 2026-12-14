# Security

How the security of Desk is checked, and the register of what
was found. The method is the skill
[security-audit](../../.claude/skills/security-audit/SKILL.md); in
security it prevails over [review.md](../review.md) and every other rule
of the kit. Nobody has to ask for it: it runs at these moments.

| Moment | What runs | Profile and scope |
| --- | --- | --- |
| Every set of tasks, before its last commit | [`security-review`](../../.claude/skills/security-review/SKILL.md), the guidance mode on the change | The change against the main branch |
| Every pull request, on GitHub | The automatic review (`.github/workflows/review.yml`) applies the same bar to security findings | The pull request |
| A phase closes (`close-phase`) | `security-audit`, full audit mode | `quick`, scoped to what changed since the last audit (`git diff <commit of the last row of audits.tsv>`); the whole repository when there is no row |
| A phase named `Security audit` closes: a milestone the plan judged critical (`start-project` puts one before the first release to real users, real money or personal data, an exposed service) | `security-audit`, full audit mode | `standard`, the whole repository |
| The kit is adopted in a project under way (`start-project`) | `security-audit`, full audit mode | `standard`, the whole repository |
| The maker asks for a security audit or a pen test | `security-audit`, full audit mode | What the maker names; `standard` and the whole repository by default |

The profile of each moment is a decision of the project: change it in
[decisions.md](../decisions.md) and in this table. `deep` costs several
times `standard` in tokens; a subscription plan reaches its limits sooner.

## What counts as a finding

By the skill, a security finding names the lower-trust actor, what it
sends or does, the control it should meet, the boundary it crosses and the
concrete result. Then:

- confirmed: the path is traced in the source and the result was
  seen, by an agent that did not find it. Only these get a severity:
  `critical`, `high`, `medium`, `low` or `info`, by the anchors of the
  skill ("Separate priority from certainty").
- needs validation: a real path whose last fact is not in the
  source (a proxy setting, a policy of the host). It has no severity; it
  names the fact and how the maker can check it.
- rejected: disproved; not registered.

A missing best practice with no reachable attack is a hardening note in
the report, not a finding. Running the project's code to prove a finding
needs a sandbox with no network, as the skill says; without one, the
finding stays "needs validation".

## What a finding blocks

| Verdict | In a set of tasks | At the end of a phase |
| --- | --- | --- |
| confirmed `critical` or `high` | Fixed before merge, with a test that fails first | Fixed before the phase closes |
| confirmed `medium` or `low` | Fixed, or a backlog row for a named phase | By the rules of the backlog |
| confirmed `info` | A line in the report | Nothing |
| needs validation | A backlog row, and the maker is asked for the missing fact | The next audit checks it again |

## The actions of the workflows

Each action in `.github/workflows` and `.github/actions` is named by its commit SHA, with its
version in a comment: `uses: actions/checkout@<40 hex digits> # v6.1.0`.
A tag or a branch can be moved by whoever publishes the action to code nobody
reviewed, and that code runs with the tokens of the job.
`scripts/security.py check` fails on any other form. Each update of the
kit brings the new SHAs of its workflows; the actions of `project.yml`
are the project's to move. A bot that moves them in the kit's workflows
(Dependabot, Renovate) would conflict with the next update of the kit,
and its pull request fails the check of the local review, which no bot
can record.

## The report of a standard audit

A `standard` or `deep` audit also gets a report as one HTML page:
`python3 scripts/security.py report <output-dir>` writes
`<output-dir>/report.html` from the skill's `REPORT.md`,
`FINDINGS-DETAIL.md` and `NEEDS-VALIDATION.md`. It holds the full
account, so it never enters the repository. Publish it where only the
maker can open it (a private claude.ai Artifact, made with the agent's
artifact tool; never a public site), then give its address to `record
--report <url>`: the dashboard links it from its audit. An agent that
cannot publish a page leaves `report` at `-` and gives the maker the path
of the file.

## The register

Kept in git and read by the dashboard. Neither file says how to exploit
anything: the full account of an audit stays in its output directory,
outside the repository, and reaches the maker in the report.

[`audits.tsv`](audits.tsv), one row per full audit:

| Column | Meaning |
| --- | --- |
| `date` | The day it ended |
| `moment` | `adoption`, `phase <id>` or `asked` |
| `profile` | `quick`, `standard` or `deep` |
| `scope` | `full`, `changes` or `paths` |
| `commit` | The commit reviewed (the next `changes` audit starts there) |
| `covered`, `units` | Coverage units checked, and in scope |
| `confirmed`, `needs_validation`, `rejected` | Records of each verdict |
| `status` | `complete` or `incomplete` |
| `validated` | `yes` when both validators of the skill passed, `no` without Node.js |
| `report` | The address of the private page that holds the full report, or `-` |

[`findings.tsv`](findings.tsv), one row per confirmed or needs-validation
finding, from an audit or a review:

| Column | Meaning |
| --- | --- |
| `id` | `S-` and a number of at least three digits, never reused |
| `verdict` | `confirmed` or `needs_validation` |
| `severity` | `critical`, `high`, `medium`, `low`, `info`, or `-` for needs validation |
| `class` | The attack class, in a few words (`Access control`, `Injection`) |
| `where` | The folder or module, never a line |
| `found` | The day it was found |
| `source` | `audit <date>` or `PR #<n>` |
| `backlog` | The backlog row that fixes or checks it, or `-` |
| `status` | `open`, `fixed`, or `rejected` when a later check disproved it |
| `closed` | The day and the pull request that closed it, or `-` |
| `fingerprint` | A short hash of the skill's fingerprint, so that the next audit recognises it |

`python3 scripts/security.py record <output-dir>` writes both after a full
audit; `python3 scripts/security.py add` registers one finding of a
review. Change `backlog`, `status` and `closed` by hand.
`python3 scripts/security.py check` (part of `scripts/check-all.sh`) checks
the columns, that every open finding that needs one has a backlog row, and
with `--phase <id>` that the phase had its audit.
