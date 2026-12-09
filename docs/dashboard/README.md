# Progress dashboard

One page that tells the maker of Desk where the project
stands and what to do about it, in three views: **Today** (how the
project is, what the agent is doing now, what waits for the maker, the
work done and to come), **Scope and decisions** (what was agreed, every
item under its phase, each change of the scope with its price, the
backlog) and **Cost and trust** (tokens and where they went, what is left
to spend, tests, code review, security, risks). `scripts/dashboard.py`
generates it from files of this repository, so nothing on it is typed by
hand. The page is in Brazilian Portuguese, the language of the owner (D-018) (`language` in
[config.toml](config.toml)) and is written for someone who does not read
code: it says what each number means and what to do next.

## Where it is published

| Where | Address | How it is updated |
| --- | --- | --- |
| Website | <https://brahm.github.io/desk/painel/> | By itself: the [Website workflow](../../.github/workflows/pages.yml) runs `ci/build-site.sh`, which regenerates it when the inventory, the roadmap, the backlog or this directory changes on `main`. The kit's own `dashboard.yml` is not used: it would deploy over the website (D-035) |
| Artifact of the owner | <https://claude.ai/artifact/KtMvLZGQdaALziw5ZHJw3u> | By the agent that ends a set of tasks, with step 3 below |

## Update it when a set of tasks ends

A set of tasks is a pull request, a phase or a thread of work. Before its
last commit:

1. Bring the sources up to date (next section).
2. Run `python3 scripts/dashboard.py --record --artifact /tmp/desk-painel.html`.
   `--record` writes today's row in [`history.tsv`](history.tsv) and the
   changes of status in `changes.tsv`; commit them with the rest of the
   change.
3. Publish `/tmp/desk-painel.html` to the Artifact above **at the same
   address**: read the address first, then publish the file with `url`
   set to it. Never publish without the address, which would create a
   second page.

The same moment is when the set of tasks gets its entry in the
[project log](../project-log.md) and its lines in
[HISTORY.md](../../HISTORY.md). The project log has a Brazilian
Portuguese copy for the owner, in the Artifact
<https://claude.ai/artifact/StkFTUPpYL7SPJuYXnCRim>: translate the new
entry and republish it at the same address. The dashboard reads none of
them, but they are kept up to date together.

## The sources, and who changes them

| File | What the page reads | When to change it |
| --- | --- | --- |
| [`config.toml`](config.toml) | Title, target, repository, time zone, language, tracks, `show_cost`, `web_fonts` | When the project starts, or adds a track |
| [`../goals.md`](../goals.md) | "What was agreed": the sentence under the title, the first paragraph of the first section and the first numbered list, whatever the language of the page | When the goal or its rules change |
| [`../inventory/*.tsv`](../inventory/README.md) | Scope, status, phase and note of every item | When an item changes status |
| [`../roadmap.md`](../roadmap.md) | The table of phases: id, name, what it delivers, rows, estimate in days | When the plan changes |
| [`phases.tsv`](phases.tsv) | The status of each phase (`not-started`, `in-progress`, `done`), the days it started and ended, and its track: `writer`, `tables`, `slides`, or `-` for a phase of the whole suite | When a phase starts or ends |
| [`forecast.tsv`](forecast.tsv) | The estimate of the plan: its day and the least, likely and most days | When the roadmap corrects its estimate |
| [`scope.tsv`](scope.tsv) | The ledger of the scope: the items it started with, then one row per change with its decision, the items it adds (`+`) or cuts (`-`), the days and tokens it costs or saves, who proposed it and why | Only by `scripts/dashboard.py --scope`, when a row enters or leaves the scope |
| [`../backlog/deferred.tsv`](../backlog/README.md) | What was left undone, and the phase it moved to | By the rules of the backlog |
| [`../decisions.md`](../decisions.md) | The decisions an agent assumed and the maker has not confirmed, each shown under "Your turn" with the sentence that confirms it; the decisions a change of scope cites | When a decision is assumed, confirmed or replaced |
| [`reviews.tsv`](reviews.tsv) | The code reviews: one row per review, local or of the pull request, with the files reviewed and skipped, the findings by severity and category, what became of them and the behaviour changes | Only by `scripts/review.py record` (`--ci PR` for the automatic review); commit it with the set of tasks |
| [`sessions.tsv`](sessions.tsv) | How the agent worked: one row per Claude Code or Codex session, with agent time, turns, tokens, code reuse, the last test run and, for Claude Code, the tokens spent building, checking and fixing | Only by the hook that runs `scripts/sessions.py record`; commit it with the set of tasks |
| [`../security/*.tsv`](../security/README.md) | The block "Security" and the third layer of "Trust": open findings by severity, those to validate, fixes and the time they took, the coverage of the last audit, the audits with the link to the report of each standard one, and the findings of the pull requests of the last 30 days. Only ids, classes, folders and severities, never how to exploit | By `scripts/security.py` and the security skills |
| `shortcut:` comments in the code | The deliberate shortcuts, their limit and when to revisit them (`python3 scripts/ponytail.py debt`) | When a shortcut is taken or removed |
| [`history.tsv`](history.tsv), [`snapshot.tsv`](snapshot.tsv), [`changes.tsv`](changes.tsv) | One row per recorded day; the status of everything at the first record; what changed since, record by record | Only through `--record` |

## Pull requests open at the same time

Every set of tasks writes these records, so two pull requests open at
the same time write the same files. Each record is kept as rows that are
only added: no file holds a total, and the scripts work the totals out
(the status of everything is `snapshot.tsv` with the changes after it;
the scope is the first row of `scope.tsv` plus the items of the others).
`.gitattributes` has git keep the rows of both branches when one is
merged into the other, so the sums stay right; the registers with ids
(inventory, backlog, decisions, lessons, security) join the same way,
and an id that comes out twice is named by the checks. Two records of the same
day leave one row in `history.tsv`, and the next record of that day
replaces it. GitHub's merge button does not read `.gitattributes`: when a
pull request shows a conflict, the agent merges the main branch into it
with git, as `close-task-set` says.

The pull requests come from GitHub (`gh api search/issues`) when `repo` is
set and `gh` answers; otherwise the page lists the pull requests of the local git history,
merged with a merge commit or squashed into one commit ("Title (#N)").

## Today

The top says in one sentence how the project is: how many items are
done, the day the work should end and how far that is from the plan. It
reads "needs attention" when a review holds a merge, a critical or high
security finding is open, or the forecast left the margin of the plan.
Under it, one segment per item shows each phase, and four signs sum up
the deadline, the scope, the cost and the trust, each with a link to the
block that explains it. A band counts what happened in the last seven
days; when the maker comes back, their browser narrows it to the days
since their last visit.

**Now** shows the item in progress and where it stands (started, partial,
done), the item finished just before it and the one that follows. The
item in progress is the one whose status changed last among the
`Started` and `Partial` rows of the phase in progress, so it is as
current as the last `--record`.

**Your turn** lists what only the maker can move: a merge held by the
review, a critical or high security finding, and each decision the agent
assumed. Each comes with a sentence ready to paste to the agent.

**The work** has three columns: what is done (by the day `--record` saw
it done, with the latest pull requests), the phases in progress with
their open items, and the queue of what comes next, in the order of the
roadmap. A track only offers its next phase when every phase without a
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
it cites no decision or one still assumed. While the inventory and the
sum of `scope.tsv` disagree, `--check` and `--record` stop and name
this command, the page shows the change as "not recorded yet", and
`scripts/status.py` says so when a session starts. The first `--record`
of a project writes where the scope started; a project that adopts the
ledger later gets its past changes from `history.tsv`, without reasons.

The chart draws the scope and the work done since the first record, the
forecast ahead as a cone from the earliest to the latest day, and a mark
at each row of the ledger.

## Cost and trust

Tokens come from `sessions.tsv`: the total, per week, per item done, and
by the task (the git branch) that cost the most. "Where the tokens went"
splits the sessions of Claude Code into building (the steps that wrote
files), checking (the steps that ran the tests), fixing (the edits made
while the last test run was failing) and reading and planning (the
rest). Sessions recorded before this measure, and those of Codex, are
left out of the split and the page says how many. "What is left to
spend" multiplies the items still to do by what each item done has cost,
with the same margin as the plan's deadline. It is an estimate.

Next to the tokens is what they would cost at API prices, marked as
such: a Pro or Max plan does not bill it, and a session without a price
(Codex) is left out. `show_cost = false` in `config.toml` hides it. The
page does not know the limits or the price of the maker's plan, so it
shows neither.

"Trust" names four layers between the agent saying "done" and the maker
counting on it: the last test run, the code reviews of the last 30 days,
the security register, and the items `Done` whose `review` column asks
for a second look. "Risks" are worked out from the records, each with
what to do: a forecast outside the margin, a scope more than 20% over
its start, a change of scope not recorded, a decision assumed for more
than a week, failing tests, a shortcut without a trigger, backlog due in
the phase in progress, and a phase closed with no security audit yet.

The blocks "How the agent worked", "Code review" and "Security" keep the
detail: the latest sessions with agent time (the time inside a turn
while the agent works, without pauses over 30 minutes), code reuse (of
the functions the new code calls or defines, the share that already
existed; shown from three on) and the result of the last test run; the
reviews with their coverage, their findings and what became of them; the
audits and the open findings. Sessions of other agents are not
recorded; their shortcuts still count.

## How an item counts as done

`scope` is `In`, `status` is `Done` and `review` is `-`. `Done` with a
reason in `review` shows as "Done, to review" and does not count.

## How the forecast is worked out

The work is measured in the estimated days of the phases. A phase that is
`done` counts whole; a phase `in-progress` counts by the share of its
inventory rows that are done; the others count nothing. The forecast is
the day the page is generated plus the share still to do of the least,
likely and most days of `forecast.tsv`. With no progress it moves one day
later each day. It is an estimate, not a commitment.

The script stops with a message when the sources disagree: a phase of the
roadmap without a row in `phases.tsv`, a phase in the inventory that the
roadmap does not have, an id used twice, an unknown status, or a scope
that changed without its row in `scope.tsv`. It warns when the row count
of a phase in the roadmap differs from the inventory. `--check` runs
those checks alone; `scripts/check-all.sh` runs it.

## Changing the page

The words are in `LABELS` at the top of the script (English and Brazilian
Portuguese); add a language by copying a block. The colours are CSS
variables in `CSS`, light by default, with a dark variant; the theme link
in the top bar switches light, dark and automatic, and the browser
remembers the choice. The type is Figtree and JetBrains Mono, loaded from
Google Fonts; `web_fonts = false` in `config.toml` uses the fonts of the
system and asks nothing of another server. Without JavaScript the three
views come one below the other and the table of every item is empty. The
footer credits the projects the measures come from.
