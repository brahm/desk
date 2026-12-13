# Progress dashboard

One page tells the maker of Desk where the project stands
and what to do about it. It has three views:

| View | What it shows |
| --- | --- |
| Today | How the project is, what the agent is doing now, what waits for the maker, the work done and to come |
| Scope and decisions | What was agreed, every item under its phase, each change of the scope with its price, the backlog |
| Cost and trust | Tokens and where they went, what is left to spend, tests, code review, security, risks |

`scripts/dashboard.py` generates the page from files of this repository,
so nothing on it is typed by hand. The page is in pt-BR
(`language` in [config.toml](config.toml)). It is written for someone who
does not read code, so it says what each number means and what to do
next.

## Where it is published

| Where | How it is updated |
| --- | --- |
| A file in the repository's site (optional) | `.github/workflows/dashboard.yml` regenerates it from `main` and publishes it with GitHub Pages. A project whose own workflow already publishes its site with Pages builds the page there instead, with `python3 scripts/dashboard.py --out SITE/dashboard/index.html`, and has no `dashboard.yml`: two workflows that deploy Pages replace each other's site |
| A hosted page of the maker (optional, for example a claude.ai Artifact) | By the agent that ends a set of tasks, with step 3 below, always at the same address: https://claude.ai/artifact/KtMvLZGQdaALziw5ZHJw3u |

The address of the page is `dashboard_url` in `docs/kit.toml`,
which fills the table above at each update of the kit.

## Update it when a set of tasks ends

A set of tasks is a pull request, a phase or a thread of work. Before its
last commit:

1. Bring the sources up to date (next section). Their history needs no
   record: the page reads it from git (below).
2. Run `python3 scripts/dashboard.py --artifact _site/dashboard.html`.
3. If the maker has a hosted page, publish `_site/dashboard.html` to it at
   the same address. With a claude.ai Artifact: read the address first,
   then publish the file with `url` set to it. Never publish without the
   address, which would create a second page.

The [project log](../project-log.md) and [HISTORY.md](../../HISTORY.md)
are built from the pull requests merged into main
(`scripts/records.py`). The dashboard does not read them.

## The sources, and who changes them

| File | What the page reads | When to change it |
| --- | --- | --- |
| [`config.toml`](config.toml) | Title, target, repository, time zone, language, tracks, `show_cost`, `web_fonts` | When the project starts, or adds a track |
| [`../goals.md`](../goals.md) | "What was agreed": the sentence under the title, the first paragraph of the first section and the first numbered list, whatever the language of the page | When the goal or its rules change |
| [`../inventory/*.tsv`](../inventory/README.md) | Scope, status, phase and note of every item | When an item changes status |
| [`../roadmap.md`](../roadmap.md) | The table of phases: id, name, what it delivers, rows, estimate in days | When the plan changes |
| [`phases.tsv`](phases.tsv) | The status of each phase (`not-started`, `in-progress`, `paused`, `done`), the days it started and ended, and its track (`-` for none) | When a phase starts, pauses or ends |
| [`forecast.tsv`](forecast.tsv) | The estimate of the plan: its day and the least, likely and most days | When the roadmap corrects its estimate |
| [`scope.tsv`](scope.tsv) | The ledger of the scope: the items it started with, then one row per change with its decision, the items it adds (`+`) or cuts (`-`), the days and tokens it costs or saves, who proposed it and why | Only by `scripts/dashboard.py --scope`, when a row enters or leaves the scope |
| [`../backlog/deferred.tsv`](../backlog/README.md) | What was left undone, and the phase it moved to | By the rules of the backlog |
| [`../decisions.md`](../decisions.md) | The decisions an agent assumed and the maker has not confirmed, each shown under "Your turn" with the sentence that confirms it; the decisions a change of scope cites | When a decision is assumed, confirmed or replaced |
| [`reviews.tsv`](reviews.tsv) | The code reviews: one row per review, local or of the pull request, with the files reviewed and skipped, the findings by severity and category, what became of them and the behaviour changes | Only by `scripts/review.py record` (`--ci PR` for the automatic review); commit it with the set of tasks |
| [`sessions.tsv`](sessions.tsv) | How the agent worked: one row per Claude Code or Codex session, with agent time, turns, tokens, code reuse, the last test run, for Claude Code the tokens spent building, checking and fixing, and the version of the kit | Only by the hook that runs `scripts/sessions.py record`; commit it with the set of tasks |
| [`../security/*.tsv`](../security/README.md) | The block "Security" and the third layer of "Trust": open findings by severity, those to validate, fixes and the time they took, the coverage of the last audit, the audits with the link to the report of each standard one, and the findings of the pull requests of the last 30 days. Only ids, classes, folders and severities, never how to exploit | By `scripts/security.py` and the security skills |
| `shortcut:` comments in the code | The deliberate shortcuts, their limit and when to revisit them (`python3 scripts/ponytail.py debt`) | When a shortcut is taken or removed |

## The history, from git

The page draws the past from the commits that changed the inventory, the
phases, the roadmap and the backlog (first parent of `HEAD`). The last
commit of each day gives the point of that day, and the difference
between two points gives what changed status. What changed in the
working tree since the last commit counts as today. Nothing of it is
stored, so there is nothing to record and nothing for two pull requests
to disagree on. A clone needs the history: the workflow fetches it all
(`fetch-depth: 0`).

## Pull requests open at the same time

The registers with ids (inventory, backlog, decisions, lessons,
security) and `scope.tsv` only gain rows, and no file holds a total: the
scope is the first row of `scope.tsv` plus the items of the others. When
one branch is merged into the other, `.gitattributes` has git keep the
rows of both, and the checks name an id that comes out twice. GitHub's merge button does not read `.gitattributes`: when a
pull request shows a conflict, the agent merges the main branch into it
with git, as `close-task-set` says.

The pull requests come from GitHub (`gh api search/issues`) when `repo` is
set and `gh` answers. Otherwise the page lists the pull requests of the
local git history: merge commits, and commits squashed as "Title (#N)".

## Today

The top says in one sentence how the project is. It gives the items
done, the day the work should end and how far that is from the plan. It
reads "needs attention" in three cases: a review holds a merge, a
critical or high security finding is open, or the forecast left the
margin of the plan. Under it, one segment per item shows each phase. Four
signs sum up the deadline, the scope, the cost and the trust, and each
links to the block that explains it. A band counts what happened in the
last seven days. When the maker comes back, their browser narrows it to
the days since their last visit.

"Now" shows the item in progress and where it stands (started, partial,
done), the item finished just before it and the one that follows. The
item in progress is the last to change status among the `Started` and
`Partial` rows of the phase in progress, by the day of the commit that
changed it.

"Your turn" lists what only the maker can move. That is a merge held by
the review, a critical or high security finding, or a decision the agent
assumed. Each comes with a sentence ready to paste to the agent.

"The work" has three columns. The first is what is done, by the day
of the commit that marked it done, with the latest pull requests. The second holds
the phases in progress with their open items. The third is the queue of
what comes next, in the order of the roadmap. A track only offers its next phase when every phase without a
track before it is done, so a common base comes first.

## The scope and its changes

"What was agreed" quotes [goals.md](../goals.md) and lists the rows
marked `Out` with their reason. The map shows every item in scope under
its phase, with the decisions its note cites.

The ledger is the part to keep honest. Every time a row enters the scope
or leaves it, the agent that made the change records it:

    python3 scripts/dashboard.py --scope "what changed and why" [--decision D-nnn] [--days N] [--by maker|agent]

`--days` is the working days the change adds to the plan, negative when
it saves them. The tokens are an estimate the script makes: what an item
done has cost so far, times the items added or cut. Without `--by`, a
change is the maker's when its decision is theirs, and the agent's when
it cites no decision or one still assumed. The inventory and the sum of
`scope.tsv` may disagree. Then `--check` stops and names this command,
the page shows the change as "not recorded yet", and `scripts/status.py`
says so when a session starts. While `scope.tsv` has no rows, the ledger
starts with the scope of the first commit of the inventory, so every
change after it needs its row. The first `--scope` writes that start
with its own row.

The chart draws the scope and the work done since the first commit. The
forecast ahead is a cone from the earliest to the latest day, and each
row of the ledger has a mark.

## Cost and trust

Tokens come from `sessions.tsv`: the total, per week, per item done, and
by the task (the git branch) that cost the most. "Where the tokens went"
splits the sessions of Claude Code in four:

| Part | The steps it counts |
| --- | --- |
| Building | The steps that wrote files |
| Checking | The steps that ran the tests |
| Fixing | The edits made while the last test run was failing |
| Reading and planning | The rest |

Sessions recorded before this measure, and those of Codex, are left out
of the split, and the page says how many. "What is left to spend"
multiplies the items still to do by the cost of each item done. It keeps
the same margin as the plan's deadline. It is an estimate.

Next to the tokens is what they would cost at API prices, marked as
such. A Pro or Max plan does not bill it. A session without a price
(Codex) is left out. `show_cost = false` in `config.toml` hides it. The
page does not know the limits or the price of the maker's plan, so it
shows neither.

"Trust" names five layers between the agent saying "done" and the maker
counting on it:

1. the last test run;
2. the code reviews of the last 30 days;
3. the security register;
4. the items `Done` whose `review` column asks for a second look;
5. how many items done point to their evidence
   (`scripts/check-evidence.py`), with those done before the check apart.

"Risks" come from the records, each with what to do. The page looks for
eight: a forecast outside the margin, a scope more than 20% over its
start, a change of scope not recorded, a decision assumed for more than a
week, failing tests, a shortcut without a trigger, backlog due in the
phase in progress, and a phase closed with no security audit yet.

Three blocks keep the detail:

- "How the agent worked" lists the latest sessions. Each has its agent
  time, the time inside a turn while the agent works, without pauses
  over 30 minutes. It also has its code reuse and the result of its last
  test run. Code reuse is the share of the functions the new code calls
  or defines that already existed, shown from three functions on.
- "Code review" lists the reviews with their coverage, their findings
  and what became of them.
- "Security" lists the audits and the open findings.

Sessions of other agents are not recorded; their shortcuts still count.

## How an item counts as done

`scope` is `In`, `status` is `Done` and `review` is `-`. `Done` with a
reason in `review` shows as "Done, to review" and does not count.

## How the forecast is worked out

The work is measured in the estimated days of the phases, so each phase
not done needs its estimate as a number (`--check` fails otherwise). A
phase that is `done` counts whole; a phase `in-progress` or `paused`
counts by the share of its inventory rows that are done; the others count
nothing. The forecast is
the day the page is generated plus the share still to do of the least,
likely and most days of `forecast.tsv`. With no progress it moves one day
later each day. It is an estimate, not a commitment.

The script stops with a message when the sources disagree. It looks for
a phase of the roadmap without a row in `phases.tsv`, a phase in the
inventory that the roadmap does not have, an id used twice, an unknown
status, and a scope that changed without its row in `scope.tsv`. It warns when the row count
of a phase in the roadmap differs from the inventory. `--check` runs
those checks alone; `scripts/check-all.sh` runs it.

## Changing the page

The words are in `LABELS` at the top of the script (English and Brazilian
Portuguese); add a language by copying a block. The colours are CSS
variables in `CSS`, light by default, with a dark variant. The theme link
in the top bar switches light, dark and automatic, and the browser
remembers the choice. The type is Figtree and JetBrains Mono, loaded from
Google Fonts; `web_fonts = false` in `config.toml` uses the fonts of the
system and asks nothing of another server. Without JavaScript the three
views come one below the other and the table of every item is empty. The
footer credits the projects the measures come from.
