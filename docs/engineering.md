# Engineering standards

The defaults of design, code, tests and safety in Desk. They
answer the questions the owner should not have to answer again in every
task. An agent applies them without being told; where a task needs
something else, that is written in its [specification](specs/README.md).
Changing a default of this page is a [decision](decisions.md).

When the project starts, this page is fitted to it: the sections that do
not apply are deleted, and the conventions of its technology (formatter,
linter, test runner, layout of the source tree, the idiom for errors) are
added under [The technology of this project](#the-technology-of-this-project).

## Design

1. **The smallest complete change.** Climb the ladder of
   [AGENTS.md](../AGENTS.md#how-the-code-is-written) and stop at the first
   rung that holds: not needed, already in the code, the standard library
   or the platform, an installed dependency, one line, and only then the
   minimum that works. No option, layer or parameter for a need nobody
   has stated; wait for the third similar case before an abstraction.
2. **Logic apart from input and output.** The rules of the domain are
   plain functions and types that touch no file, network, clock or
   screen. A thin outer layer reads, calls them and writes. The logic is
   then tested without setting anything up.
3. **Dependencies point inwards.** The outer parts know the inner ones,
   never the reverse, by the boundaries of
   [architecture.md](architecture.md). What varies or cannot be
   controlled in a test (time, randomness, the network, the file system,
   a vendor) comes in through an interface.
4. **Check data once, at the edge.** Turn untrusted input into a type
   that cannot hold an invalid value, and let the inner code rely on it.
5. **One source for each fact.** A value, a rule or a sentence of
   documentation lives in one place, and the rest is derived or links to
   it.
6. **A named pattern only when it removes a problem you already have**,
   never for one that might come. When you use one, name it in the module
   comment so the next reader recognises it.

## Code

- Names come from the domain and say what a thing is for. A function
  does one thing and fits on a screen.
- The formatter and the linter decide the style; their warnings are
  fixed, not silenced. New code looks like the code beside it.
- No dead code and no commented-out code. A `TODO`, `FIXME`, `XXX` or
  `HACK` cites its open backlog row, `TODO(B-012)`, and goes away in the
  change that closes the row. `scripts/check-backlog.py` checks both, so
  that no agent follows a note about work that is finished.
- A deliberate shortcut, a limit the expected load does not reach, is
  marked where it lives: `shortcut: <the limit>, <when to upgrade>`. It
  needs no backlog row, but it needs its trigger
  ([ponytail-debt](../.claude/skills/ponytail-debt/SKILL.md)).
- A change does what its task says. A clean-up or a bug noticed on the
  way is a backlog row and a line in the report, not part of the change,
  unless the task needs it.

## Failures

- A failure is handled where something can be done about it, and carries
  what is needed to understand it: what was being done, with what. It is
  never swallowed.
- Nothing a user can type, open or send makes the program crash or lose
  their work.
- A message to the user says what happened and what they can do, in
  their words.

## Tests

- One good test, not coverage. New non-trivial logic (a branch, a loop,
  a parser, money, security, data writes) leaves one small test; a
  trivial change needs none. An acceptance criterion that such logic
  implements has a test that cites it (`F-012 AC-3`).
- A test states a behaviour, not how the code is written: it should
  survive a rewrite that keeps the behaviour.
- Most tests exercise the logic directly and run in milliseconds. A few
  cross the edges (files, network, interface) to show the parts fit.
- Tests do not depend on the time of day, the network, random values or
  each other.
- A test can disagree with the code: its expected value comes from the
  specification or a worked example, never computed the way the code
  computes it.
- A test replaces only what crosses an edge (the network, the clock, a
  paid service), never another part of the project, and checks through
  the interface, not by reading what the code stored behind it.
- A bug is fixed by a test that fails because of it, then by the fix.
  Find the cause before changing code; a fix that only hides the symptom
  is recorded as [left undone](backlog/README.md).
- Code that reads what a stranger wrote (a parser, an importer) is also
  tested with broken and random input.

## Security and privacy

- No secret enters the repository: keys, tokens and passwords come from
  the environment, and `.env` files are ignored by git. A secret
  committed by mistake is revoked, not only deleted.
- Everything from outside the program is untrusted until checked: files,
  form fields, network answers, command-line arguments, and the text an
  AI model returns.
- Queries and shell commands are built with parameters, never by joining
  strings. Output is escaped for where it goes.
- The program asks for the least access it needs, and keeps the least
  personal data it can. Personal data is not written to logs.
- Sending data to another service, collecting usage data and adding a
  login are decisions of the owner.

## Dependencies

- Prefer the standard library and the platform. A new dependency needs a
  reason in the pull request: what it saves, that it is maintained, and
  that its licence fits the project's.
- Versions are pinned and the lock file is committed. An update is its
  own change, with the tests run.

## Data and compatibility

- A stored format, a schema and a public interface have a version. A
  change to one comes with the migration of what already exists, and
  with a test that opens data of the previous version.
- Nothing destroys the user's data without a way back: a copy, an undo,
  or a confirmation that says what will be lost.

## Performance

- Decide the size the item must handle and the time it may take when
  that matters, and write both in its specification. Measure before
  optimising, and keep the measurement as a test or a note.

## The interface

Delete this section if the project has none.

- Everything works from the keyboard and is named for a screen reader.
  Colour is never the only signal, and the text keeps its contrast.
- Every view has its empty, loading and failure states.
- Text shown to the user lives apart from the code, so that it can be
  reviewed and translated.

## Git and pull requests

- One branch and one pull request per set of tasks, small enough to read
  in one sitting. A large piece of work is split so that each part
  leaves the project working.
- A commit is one logical change with a message by
  [writing-style.md](writing-style.md). History that others have seen is
  not rewritten.
- The main branch always passes `scripts/check-all.sh`.

## Reviewing a change

Before the pull request of a set of tasks, review the whole change with
[open-code-review](../.claude/skills/open-code-review/SKILL.md): every
file of the change by the rules that match it, as the senior developer
who gets paged when it breaks, in this order: correct, safe, holds under
the expected load, tested, fast, lean ([review.md](review.md)). Fix what
is critical, high, or medium and safe to fix, and record the review; a
hook refuses `gh pr create` until then.

Once the pull request is open, `.github/workflows/review.yml` reviews it
again the same way, with a model that did not write it, and posts what
it found; a critical or high finding fails the check
([kit.md](kit.md#the-automatic-review)). That review comes after yours,
not instead of it.

## The technology of this project

Filled in when the project starts: the language and its version, the
formatter and linter with their commands, the test runner, the layout of
the source tree, and the idioms the code follows.
