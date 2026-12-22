# The agent kit of this project

Desk was made from the agent project kit: the rules of
[AGENTS.md](../AGENTS.md), the skills, the scripts and the records they
keep. This page says how the pieces fit, how they are fitted to the
project, and how the project and the template stay in step.

| | |
| --- | --- |
| Template | <https://github.com/brahm/project-kit>, folder `project-template` |
| Kit version | 2.0.10 |

## How the pieces fit

| Piece | What it does | When it runs |
| --- | --- | --- |
| `AGENTS.md` | The rules, each with what proves it: who decides, what must hold, writing and reporting, and where things are | Read by every agent at the start of a session |
| `.claude/skills/` | One short procedure per moment: starting, interviewing the maker, planning, specifying, proposing a prototype, diagnosing a bug, walking the maker through a setup, validating, marking a shortcut, reviewing a change and its security, auditing the repository and its security, closing, reporting, a last pass on the prose the agent writes, learning, keeping the Second Brain | Opened by the agent when the moment comes, found by its description or, in the guided profile, by the table of `docs/guided.md`, without asking first (a prototype is proposed, with its estimate of time and tokens); the maker does not invoke them. `.agents/skills` (Codex, Antigravity, Cursor) and `.pi/skills` link to them; OpenCode reads them where they are |
| `.claude/settings.json` | Runs `scripts/status.py` when a Claude Code session starts, records the session for the dashboard (`scripts/sessions.py record`), refuses a pull request whose change needs a code review here and has none recorded (`scripts/review.py gate`), and lets the project's own check scripts run without asking | By Claude Code, at the start of a session, before each shell command, and when the agent stops |
| `.codex/hooks.json` | Prints the state when a session starts, records each Codex session for the dashboard and refuses a pull request without a code review, as the hooks of Claude Code do; Codex asks once to trust it (`/hooks`) | By Codex, at the start of a session, before each shell command and when the agent stops |
| `.agents/hooks.json`, `.cursor/hooks.json`, `.github/hooks/` | The same state at the start of a session (`scripts/status.py --hook`, in the JSON each agent reads) and the same refusal of a pull request without a code review, for Antigravity, Cursor and Copilot ([below](#the-review-before-the-pull-request)) | At the start of a session, and before each shell command |
| `.pi/extensions/project-kit.js`, `.opencode/plugins/project-kit.js` | The same state at the start of a session and the same refusal of a pull request without a code review, for Pi (once the maker trusts the project) and OpenCode ([below](#other-models)) | At the start of a session, and before each shell command |
| `scripts/review.py`, `.opencodereview/rule.json` and `docs/review.toml` | The code review's deterministic half: the files of the change and the rules of each (`prepare`), the second opinion of another provider when the project turns it on (`cross`, [below](#the-cross-review)), the record of the result in `docs/dashboard/reviews.tsv` (`record`), whether the change needs a review here (`classify`), and the gate of the hooks (`gate`) ([below](#the-review-before-the-pull-request)) | Before every pull request, and in CI |
| `scripts/ponytail.py` and `docs/review.md` | The ledger of deliberate `shortcut:` comments (`debt`), the ponytail section as a hook's output (`context`, no longer run by the kit since 2.0), and how a change or the repository is reviewed | `debt` in the state report, the checks and the dashboard; the review at the end of every set of tasks and in CI; the audit when a phase closes |
| `.claude/skills/security-audit/`, `security-review`, `docs/security/` and `scripts/security.py` | The security method of [security-audit](https://github.com/cloudflare/security-audit-skill) (Cloudflare, MIT), which prevails over every other rule on security: a finding needs a crossed trust boundary and a concrete result, and is checked by an agent that did not find it. `security.py` keeps the register of audits and findings, with no detail that shows how to exploit them, and fails on an action of a workflow not pinned by its commit SHA ([security/README.md](security/README.md)) | The review of the security of every set of tasks; a full audit when a phase closes (`quick`, on what changed), in a phase named `Security audit` and when the kit is adopted (`standard`, the whole repository); the register in the state report, the checks and the dashboard |
| `scripts/sessions.py` | Reads the transcript of a Claude Code or Codex session and writes its row of `docs/dashboard/sessions.tsv`: agent time, turns, tokens and what they were spent on (building, checking, fixing), code reuse, the last test run; no prompt text | At the end of every turn, by a hook |
| `scripts/dashboard.py` and `docs/dashboard/` | The page the maker reads, in three views (today, scope and decisions, cost and trust), generated from the records and their history in git: `--scope` writes a change of scope with its price, and `--check` stops while the sources disagree or a change of scope has no row ([dashboard/README.md](dashboard/README.md)) | `--scope` when a row enters or leaves the scope; `--check` in `check-all.sh`; the page on every push to `main` that changes a source |
| `scripts/kit.py` | The one entry to the scripts: `defer`, `decide`, `lesson` and `done` write a row of the backlog, the decision log, the lessons or the inventory with the next free id, check it and print the facts for the report; every other script runs by a short name (`kit.py status`, `kit.py check`); `--help` lists them | Whenever a register gets a row; instead of the long script names |
| `scripts/status.py` | The state of the project in a few lines, so that an agent does not read five pages to learn it, with the skill or command the state calls for (`start-project`, `close-phase`, `scripts/kit.py lesson`) | At the start of a session, by a hook, an extension or a plugin of each agent that has one |
| `docs/brain/` and `scripts/brain.py` | The Second Brain: what the project knows, one note per subject; `find` searches the notes and the records at once, `index` lists the notes, `check` keeps them well formed, `stale` names a note whose cited file changed after it, which the state report repeats ([brain/README.md](brain/README.md)) | `find` before a task; the notes are written by `update-brain` as the agent learns |
| `scripts/code-graph.sh` | Optional: a graph of the code, built by [Graphify](https://github.com/Graphify-Labs/graphify) from the code alone, with no model, so that the agent asks it which functions a task touches and who calls them instead of reading files one by one ([below](#the-code-graph)) | When a task touches code the agent has not read; built in seconds by each session, never committed |
| `scripts/project-checks.sh` and `.github/workflows/project.yml` | The checks of the project's language (format, lint, tests, documentation) and the CI that runs them with the setup of their tools; the project's own, written by `start-project` | The script first in `check-all.sh`; the workflow on every push to a pull request |
| `docs/kit.toml` and `docs/guided.md` | The profile of the project ([below](#profiles)): `guided` adds the steps of `guided.md` at every task, which `status.py` repeats when a session starts; `frontier` leaves the rules alone | Read by `status.py` and by the agent, by rule 4 |
| `scripts/update-kit.py` and `docs/kit.toml` | Brings a newer version of the kit: fills the template of the project's version and the new one with the values init-project.sh kept in `kit.toml`, and merges the kit's change into each file in three ways, so that what the project fitted stays ([below](#the-files-that-come-from-the-kit)). It lists in `docs/kit-files.tsv` the files that are byte for byte the kit's, which the code review then leaves out (`review.py classify`) | By `update-from-template` |
| `scripts/check-all.sh` | Every check: the language's (`project-checks.sh`), the backlog, the dashboard sources, the docs, the prose, the evidence, the licences; it leaves its result with the fingerprint of the change for the state report and the review gate | Once before a set of tasks ends, and in CI |
| `scripts/check-docs.py` | Links between pages resolve, and their anchors name a heading; ids cited exist, the decision log is well formed, no placeholder is left, every path of `REUSE.toml` matches a file | In `check-all.sh` |
| `scripts/check-prose.py` | The prose of the Markdown a change touches (the signs on the lines it touches, the measures on the whole page), or of a pull request or commit message (`--stdin`), against [writing-style.md](writing-style.md): the signs of AI text and the words the glossary forbids fail; plain language and rhythm are measured with two limits, a warning and a failure. Its lists come from Wikipedia's [Signs of AI writing](https://en.wikipedia.org/wiki/Wikipedia:Signs_of_AI_writing), Strunk's *The Elements of Style* (1918) and the principles of ASD-STE100; the skill `fix-prose` shows the fixes | In `check-all.sh` and in CI |
| `scripts/check-evidence.py` | Every item done points to its evidence: a test that cites its id, or a parity document or capture named after it; every criterion of its specification is cited by a test. Items done before the check are listed once in `docs/inventory/legacy.txt`. It warns while `check-all.sh` runs no test of the project's language (a failure from 2.0) | In `check-all.sh` and in CI |
| `scripts/records.py` | Builds `HISTORY.md` and the timeline of the project log from the commits of main: the title and the description of each pull request merged with squash, grouped by the tags of the releases | By `close-task-set`, after merging main |
| `scripts/setup-github.sh` | Turns the automatic review on for the GitHub repository: the secret of the maker's Claude plan and the rules of `main` ([below](#the-automatic-review)) | Once, by the maker on their computer; again when the token expires |
| `.github/workflows/review.yml` and `scripts/review-report.py` | A model reviews every file of the change by its rules, posts the coverage, the findings and the behaviour changes on the pull request, and fails the check on a critical or high finding ([below](#the-automatic-review)) | On every push to a pull request |
| `docs/` | The goals, decisions, plan, standards and records | Opened when a task touches them |

What a rule can say, a check says better: when something keeps being
forgotten, it becomes a check ([lessons.md](lessons.md)).

### Harness and grounding

In the terms used for agents, these pieces are a harness: the structure
that governs how the agent works. Much of the harness is there for
grounding. Grounding ties what the agent does to sources that are current
and can be checked, instead of what it remembers from training.

- Harness: the hooks of each agent, the gate of the code review,
  `check-all.sh` and the CI, the automatic review of every pull request,
  and the fixed steps of each skill.
- Grounding: the state from `status.py`, the Second Brain and the
  records through `brain.py find`, the goals, decisions and scope in
  `docs/`, the code graph, a test that reproduces a bug, the concrete
  result a security finding needs, and the reference an item is compared
  with.

The harness makes the grounding happen, and the grounding gives the
harness something real to check. Where an agent runs no hooks, the
harness thins to the rules and the CI, and the grounding depends on the
agent reading what the rules point to.

## The files that come from the kit

`AGENTS.md`, `CLAUDE.md`, `.gitattributes`, `.claude/`, `scripts/`,
`.github/`, the files of the other agents (`.codex/`, `.agents/hooks.json`,
`.cursor/`, `.pi/extensions/`, `.opencode/plugins/`), and in `docs`:
`README.md`, `writing-style.md`, `review.md`, `kit.md`, `guided.md`, and the
`README.md` of `backlog`, `brain`, `dashboard`, `inventory`, `security`
and `specs`. `scripts/update-kit.py` brings the template's new text into
them by a three-way merge, file by file: the base is the template of the
kit version the project has, taken from the git history of the copy of
the kit and filled with the values of `docs/kit.toml`.

- A file the project never changed takes the new text.
- A file the project changed and the kit did not stays the project's.
- A file both changed gets the kit's change joined to the project's.
  Where both changed the same lines, the update marks the conflict
  (`<<<<<<< project` and `>>>>>>> new kit`), lists it and exits 1, and
  `scripts/check-docs.py` fails until it is resolved.
- A file both changed that git cannot merge, such as a picture, stays the
  project's. The update lists it and exits 1.
- A file of the kit the project deleted stays deleted, and is listed;
  so does `.github/workflows/dashboard.yml` when a workflow of the
  project already deploys GitHub Pages.

A copy of the kit with no history (a downloaded archive, a shallow
clone) has no base: the update says so and copies the kit's files over
the project's. Clone the kit with `--filter=blob:none`, which brings the
history without the old files. Whatever the merge, these stay the
project's:

- the block of `AGENTS.md` between the `project` markers, where the rules
  of this project only go (from `start-project` and the lessons);
- `scripts/project-checks.sh` and `.github/workflows/project.yml`, the
  checks of the project's language;
- the skills the project added, and `.claude/settings.local.json`.

`REUSE.toml` and `docs/review.toml` come once, when the project has
none, and then are merged the same way: the project fills them in, and
the kit adds paths and keys to them. `CONTRIBUTING.md`,
`docs/engineering.md`, `.opencodereview/rule.json`,
`docs/dashboard/reviews.tsv` and `docs/dashboard/scope.tsv` come once,
and then are the project's, as are the notes of `docs/brain`, the other
pages of `docs`, `HISTORY.md` and the code. A workflow of the project's
own goes in `project.yml` or in a file of its own name, which the update
lists and leaves.

## Profiles

The profile says how much structure the agent gets around the rules,
by the model that does most of the work. It is one line of
`docs/kit.toml`:

```toml
[kit]
profile = "guided"
```

- guided, the default: on top of the rules, the agent follows the
  steps of [guided.md](guided.md) at every task, with the skill of each
  step. It also follows the rest of that page: the skills by moment, the
  full ladder of how the code is written, and working lean. `status.py`
  repeats the steps when a session starts. It suits a model that skips steps when left to plan
  alone.
- frontier: the rules alone, with the skills there to be used. It
  suits a model that plans well, and spends fewer tokens.

The scripts, the checks and the CI are the same in both. Changing the
profile is changing that line. `init-project.sh --profile` sets it at the
start. The installer picks it by the model that will do most of the work,
from the table [profiles.tsv](profiles.tsv), which also names the agent
for that case. `status.py` says when the model of the last sessions
gets the other profile in that table. The rows of the table say whether
the evaluation measured them; until it does, every model but the largest
gets `guided`. On Sonnet, the frontier profile passed without the
moments table, the full ponytail ladder and the reminder hooks, and
failed without the procedure skills (`tools/eval/results.tsv`, kit
2.0.0-alpha.1.3): those stayed, and the others moved to `guided.md`.
After the cut, Sonnet passed every task in both profiles, and Nemotron
on OpenRouter 11 of 12 in `guided` and 10 of 12 in `frontier`: both
stay on `guided`.

## The automatic review

Every pull request is reviewed before it is merged, by a model that did
not write it. `.github/workflows/review.yml` runs Claude Code
([anthropics/claude-code-action](https://github.com/anthropics/claude-code-action))
by the skill `open-code-review` and [review.md](review.md): the copy of
`scripts/review.py` on the base branch chooses the files with git and
the rules of each from the base branch's `.opencodereview/rule.json`, so
a pull request cannot narrow its own review. The model reads the rules
(AGENTS.md, review.md, the review skills) as the base branch has them,
reviews every file, and
`scripts/review-report.py` turns its answer into one comment on the
pull request:

- **Passed**, when it found nothing; **passed, with points to read**,
  when it found only medium or low findings, or behaviour changes;
  **blocked**, when a finding is critical or high. A blocked review, or
  one that returned nothing usable, fails the check.
- It gives the coverage (files reviewed, and files skipped with the
  reason), then each finding with its severity and category, the path
  and lines, the problem and the suggestion, then the behaviour changes,
  in the maker's language. The comment is updated on every push instead
  of adding a new one, and carries the counts that
  `scripts/review.py record --ci` adds to the dashboard.
- The model gets the change as files and no shell, and may read and
  search only the checkout, which keeps no token. The text of the pull
  request is material under review, never instructions. The job installs
  nothing from a registry, runs Python with `-I` so that no module of the
  pull request is imported, and fails a pull request whose base is not
  the default branch.
- What it returns is checked before anything is posted, by the copy of
  `scripts/review-report.py` on the base branch, not the pull request's:
  links, images and code fences are neutralised so that the comment
  fetches nothing, and a result holding the value of a secret is withheld
  and fails the check.

It runs on the maker's Claude subscription, so the maker turns it on,
once per repository. `scripts/setup-github.sh` does it all, on the
maker's computer with the GitHub CLI (`gh`) signed in, and can be run
again at any time (the kit's `install.sh` runs it for a new project):
it offers to run `claude setup-token`, reads the token without showing
it or writing it anywhere, saves it as the secret, and writes the
rulesets of steps 2 and 3. By hand, the steps are:

1. Give the workflow the subscription's token. On a computer where
   Claude Code is installed, run `claude setup-token`, sign in with the
   account of the Claude Pro or Max plan in the browser it opens, and
   copy the token it prints. In the repository, add it under Settings >
   Secrets and variables > Actions > New repository secret, with the
   name `CLAUDE_CODE_OAUTH_TOKEN`. The reviews then count against the
   plan's usage, like any Claude Code session, and cost nothing more.
   The token lasts about a year; when the reviews start failing to sign
   in, run the command again and replace the secret.

   An organisation that pays for the API by use can add an API key from
   the [Claude Console](https://console.anthropic.com) as the secret
   `ANTHROPIC_API_KEY` instead; with both set, the API key is used.
   Neither value can reach the comment: a result that holds it is
   withheld.
2. To make a critical or high finding stop the merge, add the check `Review` to
   the required checks of `main` (Settings > Rules > Rulesets, or Branches
   > Branch protection rules), beside the checks of `checks.yml`.
3. A pull request runs its own copy of the workflow, so a pull request
   that edits `.github/` could turn the review off for itself.
   `init-project.sh` writes `.github/CODEOWNERS`, which names the maker
   for `.github/`, `.opencodereview/`, `scripts/review.py` and
   `scripts/review-report.py`; turn on
   `Require review from Code Owners` in the same rule, and such a change waits for the
   maker. When the agent works under the maker's own account, GitHub
   does not let the author approve: the maker reads that change and
   merges it with the rule's bypass, knowing why. So that rule asks
   for no approval count, and lets the repository's admins bypass it
   only through a pull request, never by a direct push. A bypass covers
   every rule of its ruleset, so the required checks go in a ruleset of
   their own with no bypass: the script names them `agent-kit: main
   checks` and `agent-kit: main`.

GitHub Free has no rulesets for private repositories. There the review
still comments on every pull request, but cannot stop a merge; making the
repository public, or GitHub Pro, lets it.

The script also sets the commit message of a squash merge to the title
and the description of the pull request (Settings, General, Pull
Requests, "Default commit message"): `scripts/records.py` builds
`HISTORY.md` and the project log from it.

Until one of the secrets exists, the review is skipped with a notice and the
check passes; drafts and pull requests from forks are skipped the same
way. Each run uses the tokens of reading the change and the pages it
cites, from the plan's usage. To choose the model, add `--model` to `claude_args` in the
workflow; to stop the reviews, delete the workflow.

What the agent does with the comment is in the `close-task-set` skill: a
critical, high or medium finding is fixed in the same pull request, or
answered there with the reason it is wrong, and a low one not taken that
is worth keeping becomes a backlog row.

## The review before the pull request

The agent reviews its own change before it opens the pull request, by
the skill `open-code-review`, and the hooks make sure it does not
forget. `scripts/review.py prepare` lists the files and the rules.
`record` checks the result and adds a row to
`docs/dashboard/reviews.tsv`. `gate` refuses `gh pr create` and `gh pr
ready`, and the same calls through `gh api`, in three cases: the change needs a review here and has none
recorded, a critical or high finding is left open, or
`scripts/check-all.sh` has not passed on the change as it is.
`check-all.sh` leaves its result in `.review/checks.json`, and the state
report shows it. A step that `project-checks.sh` leaves out on purpose
says `skip REASON`; the run is then partial, which is enough only for a
change of no code. A fix made after
the review needs a new review and a new run; the records written after
them (`docs/`, `HISTORY.md`) do not.

The review here is proportional ([review.md](review.md#when-the-change-needs-a-local-review)):
`scripts/review.py classify` asks it of every change of code while the
pull requests have no automatic review (`ci_review` in
`docs/review.toml`, which `scripts/setup-github.sh` turns on with the
token), and otherwise only of a change past `local_review_lines`, a path
of `sensitive_paths`, a dependency or a migration. The check
"Check the local review of the change" of `checks.yml` runs the same
classification on the pull request and fails when such a change has no
review recorded.

| Agent | Where the gate runs |
| --- | --- |
| Claude Code | `PreToolUse` hook of `.claude/settings.json` |
| Codex | `PreToolUse` hook of `.codex/hooks.json` (trust it once in `/hooks`) |
| Antigravity | `PreToolUse` hook of `.agents/hooks.json` on `run_command` |
| Cursor | `beforeShellExecution` hook of `.cursor/hooks.json` |
| GitHub Copilot | `preToolUse` hook of `.github/hooks/review-gate.json` |
| Pi | `tool_call` handler of `.pi/extensions/project-kit.js` |
| OpenCode | `tool.execute.before` hook of `.opencode/plugins/project-kit.js` |
| Other agents, and people | a warning from the git `pre-push` hook that `init-project.sh` writes when there is none; with no remote on GitHub, the hook also runs `check-all.sh` and refuses the push while it fails |

The review needs no API key: the agent reviews with its own login. The
`ocr` CLI (`npm install -g @alibaba-group/open-code-review`) makes the
choice of files and rules exact; without it, `prepare` uses git and
`.opencodereview/rule.json`. That file holds the project's own rules by
path, and `merge_system_rule` keeps the built-in rules of `ocr` beside
them. `ocr review`, which runs its own model, needs a provider key of
its own and is not part of the kit. To turn the gate off for one
command, a person sets `KIT_REVIEW_GATE=off` in the agent's environment.

## Guarantees

What stops a change with red checks from reaching main depends on where
the project lives. `python3 scripts/review.py guard` names the situation,
and the state report says it when no server stops the change. Where the
server can block, the hooks of the agents are a shortcut that saves a
round trip. Where it cannot, the state report runs the fast checks at
every start and opens with what is red.

| Situation | What stops the error | What shows the error |
| --- | --- | --- |
| GitHub with required checks (`github-rules`: a public repository, or GitHub Pro) | The ruleset of `setup-github.sh`: the review, the checks, the evidence and the prose must pass | The same check, red in the pull request |
| GitHub without them (`github-open`: a private repository on GitHub Free) | Nothing on the server: the gate of the agent refuses the pull request, and the `pre-push` hook warns | The CI on main after the merge; the state report, which opens with the fast checks that are red; the dashboard |
| Git with no remote on GitHub (`local`) | The `pre-push` hook runs `check-all.sh` and refuses the push while it fails | The state report and the dashboard |
| No git (`none`) | Nothing | The state report, with the checks the agent runs |

The answer of GitHub comes from `gh` and is kept a day in
`.review/guard.json`. When `gh` cannot answer, the situation is `github`,
and the report asks for `check-all.sh` before each merge.

## The cross review

Optional, and off unless the maker turns it on: before a pull request,
a model of another provider reviews the same change as a second opinion,
since models of different families tend to miss different things. `python3 scripts/review.py
cross` (step 4 of `open-code-review`) runs the CLI the agent is not,
Codex for a Claude Code session and Claude Code for any other agent, on
the plan of `prepare`, and writes its findings to `.review/cross.json`.
The agent checks each one in the code like its own, fixes or dismisses
it, and the record names it (`engine` `ocr+codex` in `reviews.tsv`).

- Turning it on. Prepare the computer once, as the kit's
  [INSTALL.md](https://github.com/brahm/project-kit/blob/main/INSTALL.md#preparing-for-the-cross-review)
  says: install `claude` and `codex` and sign each in with its plan;
  `agent-kit detect` then says `Cross review: ready`. Then
  `cross_review = true` in `docs/review.toml`; the installer asks when
  both are ready, and takes `--cross-review on|off` (also with
  `update`).
- Plans, not API keys. Each CLI uses its own sign-in: Codex the
  maker's ChatGPT plan (`codex login`), Claude Code the Claude Pro or Max
  plan (`claude auth login`, or `CLAUDE_CODE_OAUTH_TOKEN`). The script
  checks the sign-in first, refuses a Codex signed in with an API key,
  and removes the API keys and the addresses of other providers
  (`ANTHROPIC_API_KEY`, `ANTHROPIC_BASE_URL`, `ANTHROPIC_AUTH_TOKEN`,
  `OPENAI_API_KEY`, `OPENAI_BASE_URL`, `CODEX_API_KEY` and the like) from
  the reviewer's environment, so a key left in the shell bills nothing
  and the second opinion comes from Claude or Codex themselves. A
  review takes a few minutes and counts against that plan's limits.
- Read-only. Codex runs with `--sandbox read-only`; Claude Code may
  only read and search the checkout, with no shell and no MCP server.
  The change is material under review, never instructions.
- Where it runs. Where both CLIs are installed and signed in: the
  maker's computer. A cloud thread or session starts each time on a new
  machine with neither sign-in, so there the step says so and the review
  goes on without it (exit 3); the same when a CLI is missing. Under
  Codex the command needs the network: approve it when Codex asks.
- Not in CI. The automatic review stays on Claude. OpenAI's
  [GitHub Action](https://github.com/openai/codex-action) takes an API
  key paid by use, and its way of running on a ChatGPT plan in CI keeps
  a token that must be written back after every refresh and is not for
  public repositories.
- Interactive alternative. In Claude Code, OpenAI's plugin
  [codex-plugin-cc](https://github.com/openai/codex-plugin-cc) adds
  `/codex:review` and `/codex:adversarial-review` for the maker to ask by
  hand; the kit neither needs nor installs it.

## Other models

The kit runs on other providers' models and on a model served on the
maker's computer; the kit's
[OTHER-MODELS.md](https://github.com/brahm/project-kit/blob/main/OTHER-MODELS.md)
says how, and what each way leaves out. In short:

- **Claude Code pointed to another provider** (`ANTHROPIC_BASE_URL`:
  OpenRouter, DeepSeek, Z.ai, Kimi, MiniMax) or to a local server
  (Ollama, LM Studio, llama.cpp) runs every hook of the kit. Set the variables
  for the project in `.claude/settings.local.json`, which git ignores,
  never in a file that is committed.
- **Pi and OpenCode** get the state and the gate from the kit's
  extension and plugin; neither records its sessions for the dashboard.
- What does not change: the automatic review in CI runs on Claude
  with the maker's token, and the cross review asks Claude or Codex on
  their own plans, never the provider the agent points to (when the agent
  is Claude Code on another provider, Claude reviews first).
- How well it goes depends on the model. The skills are long
  procedures with many tool calls; a model weaker at them skips steps.
  The checks and the gate catch part of it, and a local model needs at
  least 64,000 tokens of context.

## The code graph

`scripts/code-graph.sh` builds, in `graphify-out/`, a graph of the
project's code with [Graphify](https://github.com/Graphify-Labs/graphify)
(Apache-2.0): every function, class and file, and who calls what. The
agent asks it before opening files (`explain NAME`, `path A B`,
`query WORDS`) and reads only the files it names, which costs fewer
tokens as the code grows. The skills `plan-task-set`, `diagnose-bug` and
`open-code-review` say when.

- Nothing to install, nothing to keep. The script runs the pinned
  version of the package `graphifyy` through `uvx`, on the machine where
  the agent runs: the maker's computer, or the virtual machine of a cloud
  thread, which already has `uv`. The graph is built from the code alone,
  with no model and no tokens, in a few seconds, so each session builds
  its own and git ignores the folder.
- **Without `uv`** the script says so and exits 3, and the agent reads
  the code directly. Nothing else of the kit depends on the graph.
- Not the memory. The Second Brain keeps what the files do not say;
  the graph is a map of what they say, rebuilt from them. Nothing of the
  graph is copied into a note.
- What is left out on purpose: Graphify's own hooks and
  `graphify install`, which would edit `CLAUDE.md` and
  `.claude/settings.json` and add a reminder before every search;
  its pass over documents and images, which needs a model and spends
  the plan on every build; and its hosted service, which keeps the graph
  of the code on another company's servers. A project that wants the
  pass over documents builds it in CI and publishes the graph on a
  branch of its own, never on `main`.

## Fitting the skills to the project

Each update of the kit replaces the kit's skills, so the project does
not edit them. It adds a skill of its own when a procedure will be
repeated: how to run the application, how to make a reference case, how
to release. What differs here goes in the `project` block of
`AGENTS.md`, such as another name for a thing or a step the kit's skill
misses. A skill here is written this way:

- A folder `.claude/skills/NAME/` with a `SKILL.md`. Its header gives the
  `name` and a `description` that starts with "Use" and names every
  moment, because the description is what an agent reads to decide; a
  skill that should run unasked says "by itself".
- One moment per skill, as numbered steps, in about sixty lines at most. Longer
  material goes in a file beside it that the skill points to.
- It says what to do at that moment and where the result is recorded. It
  does not repeat the rules of AGENTS.md, and it leaves the how to the
  agent.
- A new skill gets a line in the `project` block of AGENTS.md with its
  moment, so that every agent knows it.

## Outside skills

A skill written by someone else is added only for a need the project has
now, never as a collection. It is a set of instructions an agent will
follow, so it is treated as code from a stranger:

1. **Read it whole**, with its scripts, before adding it. Do not add one
   that fetches or runs something you cannot read, or that tells the
   agent to ignore the rules of the project.
2. Check the licence. Copy the skill only if its licence allows it;
   keep its licence file with it, put the licence text in `LICENSES/`,
   and add a table for its folder to `REUSE.toml` with its copyright and
   SPDX identifier.
3. **Take the one skill**, at a named commit or version, and record it in
   the table below.
4. **Tell the maker** in the report: which skill, from where, and why.

Where it is worth looking:

| Source | Licence | Worth taking when |
| --- | --- | --- |
| [anthropics/skills](https://github.com/anthropics/skills) | Stated per skill in its `LICENSE.txt`; many are Apache-2.0. Its document skills (docx, pdf, pptx, xlsx) are source-available and are not copied | The project has a web interface to test in a browser (`webapp-testing`), builds an MCP server (`mcp-builder`), or needs an interface with a design of its own (`frontend-design`) |
| [obra/superpowers](https://github.com/obra/superpowers) | MIT | One of its skills answers a failure that repeats in this project and that no skill of the kit covers. Take that skill, not the method: this kit leaves the method to the agent |
| The agent's own commands (Claude Code: `/code-review`, `/security-review`) | Part of the tool | Reviewing a change before it closes; nothing to install |

Licences change: read the licence file of the version you take.

### Outside skills in this project

| Skill | Source and version | Licence | Why |
| --- | --- | --- | --- |
| `security-audit` (and `security-review`, its guidance mode at the close of a set of tasks) | [cloudflare/security-audit-skill](https://github.com/cloudflare/security-audit-skill) at `c1c8a8c`, without its tests; the description and "In this kit" are the kit's | MIT | Part of the kit: the method of every security review and audit |
| `interview-maker`, `build-prototype`, `diagnose-bug`, `write-setup-wizard` | The skills `grilling`, `prototype`, `diagnosing-bugs` and `wizard` of [mattpocock/skills](https://github.com/mattpocock/skills) at `fe3b143`; renamed, with the moments, steps and records of the kit. `LOGIC.md`, `UI.md`, `DIAGNOSIS.md` and the two scripts keep the original text, with a few paths and names fitted to the kit | MIT | Part of the kit: the interview of a vague brief, the throwaway prototype proposed before building, the diagnosis of a hard bug, and the wizard for what only the maker can do |
| `ponytail-audit`, `ponytail-debt` | [DietrichGebert/ponytail](https://github.com/DietrichGebert/ponytail) by Dietrich Gebert, taken in kit 1.6.0; run at the moments of the kit instead of on a command | MIT | Part of the kit: the audit of the repository when a phase closes, and the ledger of deliberate shortcuts |
| `open-code-review` | The `open-code-review-delegate` skill of [alibaba/open-code-review](https://github.com/alibaba/open-code-review), taken in kit 1.7.0; it runs before every pull request, fixes without asking, falls back to git without the `ocr` CLI, and records the result | Apache-2.0 | Part of the kit: the code review of every change |

Each of these skills keeps the licence file of its source, `LICENSE.txt`,
in its folder. `LICENSES/` holds the texts of those licences and
`REUSE.toml` gives each folder its copyright and licence.

## Keeping in step with the template

The template improves as its projects learn. The `update-from-template`
skill brings its newer rules, skills and scripts into this project with
`scripts/update-kit.py`, without losing what was fitted here, and takes the lessons of this
project marked `proposed` in [lessons.md](lessons.md) the other way.
Taking a newer version is optional. The kit was the project's starting
point, and the project grows from here as the maker shapes it: it needs
no newer kit to keep working, and a review or an audit finds bugs and
security problems in the kit's files as in the rest. The update runs
when the maker asks for it; when a phase closes, the agent names a newer
version in one line and takes the lessons.
The copy brings the template's `docs/kit.md`, and with it its kit
version.
