#!/usr/bin/env python3
# SPDX-FileCopyrightText: 2026 Desk contributors
# SPDX-License-Identifier: GPL-3.0-or-later
"""Builds the dashboard of the project from files of the repository.

Usage: scripts/dashboard.py [--out FILE] [--artifact FILE]
                            [--check] [--date YYYY-MM-DD] [--no-prs]
       scripts/dashboard.py --scope "WHAT CHANGED AND WHY"
                            [--decision D-nnn] [--days N] [--by maker|agent]

  --out FILE       write the page as a whole HTML document (a website)
  --artifact FILE  write it as a fragment without <html>, <head> and
                   <body>, the form a hosted page such as a claude.ai
                   Artifact is published in
  --check          only check that the sources agree, and write nothing
  --date           the day the page is generated for (default: today in
                   the time zone of config.toml); for tests
  --no-prs         do not ask GitHub for the pull requests; read the
                   merged pull requests of the local git history instead
  --scope TEXT     add a row to docs/dashboard/scope.tsv: the number of
                   items in scope changed (or one item was swapped for
                   another), and TEXT says what changed and why.
                   --decision names the decision behind it, --days the
                   days it adds to the deadline (negative when it saves
                   them), --by who proposed it. --check fails
                   while the scope changed and no row says why

The page has three views. "Today" says how the project is, what the agent
is doing now, what waits for the maker and what is done, in progress and
next. "Scope and decisions" says what was agreed, what stays out, the map
of the scope, each change of scope with its price, and the backlog. "Cost
and trust" says what the tokens went on, what is left to spend, and what
stands behind an item called done.

Every number on the page is read from a file of the repository:

  docs/dashboard/config.toml    title, repository, language, tracks
  docs/goals.md                 what the project is and what "done" means
  docs/inventory/<track>.tsv    the items, their scope, status and phase
  docs/roadmap.md               the phases and their estimates in days
  docs/dashboard/phases.tsv     which phases started and ended
  docs/dashboard/forecast.tsv   the estimate of the plan, in days
  git log of the files above    one point per day a commit changed them,
                                and what changed status that day
  docs/dashboard/scope.tsv      where the scope started and each change of
                                it, with its price (--scope)
  docs/backlog/deferred.tsv     what was left undone
  docs/decisions.md             the decisions, and those assumed by an
                                agent that the maker has not confirmed yet
  docs/dashboard/sessions.tsv   how the agent worked in each session
                                (scripts/sessions.py, run by a hook)
  `shortcut:` comments          the deliberate shortcuts in the code
  docs/security/*.tsv           the security audits and the open findings
                                (scripts/security.py)
  docs/dashboard/reviews.tsv    the code reviews, local and of the pull
                                requests (scripts/review.py record)

The recent pull requests come from GitHub (`gh api search/issues`), or
from the merged pull requests of the git history when `gh` cannot answer. How the numbers
are worked out is in docs/dashboard/README.md. Needs Python 3.11 or later.

The history is not stored: it is read from the commits of the sources
(first parent of HEAD), so pull requests open at the same time have
nothing of it to merge. The scope is the first row of scope.tsv plus the
items each later row adds or cuts; two branches that both add a row
merge without conflict (`merge=union` in .gitattributes).
"""
import argparse
import collections
import csv
import datetime
import html
import json
import math
import pathlib
import re
import subprocess
import sys
import tempfile
import tomllib
import types
import zoneinfo

ROOT = pathlib.Path(__file__).resolve().parent.parent
HERE = ROOT / 'docs' / 'dashboard'

# The states of an item in scope, in the order the bars stack them. `done`
# is the only one that counts as finished.
STATES = ['done', 'review', 'partial', 'started', 'missing']
STATUS_TO_STATE = {'Partial': 'partial', 'Started': 'started', 'Missing': 'missing'}
PHASE_STATUSES = ['not-started', 'in-progress', 'paused', 'done']
SCOPE_COLUMNS = ['date', 'decision', 'items', 'days', 'tokens', 'by', 'what']

# The words of the page, per language. Add a language by copying a block.
# A pair is a phrase with a count: its singular and its plural.
LABELS = {
    'en': {
        'done': 'Done', 'review': 'Done, to review', 'partial': 'Partial', 'started': 'Started',
        'missing': 'To do', 'out': 'Out of scope', 'na': 'Not applicable',
        'not-started': 'Not started', 'in-progress': 'In progress', 'paused': 'Paused', 'phase-done': 'Done',
        'n-items': ('{n} item', '{n} items'), 'n-done': ('{n} done', '{n} done'),
        'n-review': ('{n} to review', '{n} to review'), 'n-doing': ('{n} in progress', '{n} in progress'),
        'n-todo': ('{n} to do', '{n} to do'), 'n-out': ('{n} out of scope', '{n} out of scope'),
        'n-days': ('{n} day', '{n} days'), 'n-sessions': ('{n} session', '{n} sessions'),
        'n-reviews': ('{n} review', '{n} reviews'), 'n-rows': ('{n} row', '{n} rows'),
        'and-more': ('and {n} more', 'and {n} more'), 'more-items': ('{n} more item', '{n} more items'),
        'of': '{a} of {b}', 'of-word': 'of',
        'views': 'Views of the dashboard', 'v-today': 'Today', 'v-scope': 'Scope and decisions',
        'v-cost': 'Cost and trust', 'in-view': 'In this view',
        'theme': 'Theme', 'theme-auto': 'automatic', 'theme-light': 'light', 'theme-dark': 'dark',
        'copy': 'Copy sentence', 'copy-q': 'Copy question', 'copied': 'Copied',

        'hero-phase': 'Phase {n} of {total} · {name}', 'no-current': 'No phase in progress',
        'stamp': 'updated {date} · commit {commit}',
        'h-well': 'The project is going well.', 'h-attention': 'The project needs attention.',
        'h-starting': 'The project is starting.', 'h-done': 'The project is finished.',
        'h-all': ('The {n} item in scope is done.', 'All {n} items in scope are done.'),
        'h-count': ('{done} of {n} item in scope is done', '{done} of {n} items in scope are done'),
        'h-forecast': ', and the work should end on {date}, {slip}.',
        'fc-same': 'the same as the plan',
        'fc-later': ('{n} day later than the plan', '{n} days later than the plan'),
        'fc-earlier': ('{n} day earlier than the plan', '{n} days earlier than the plan'),
        'hero-need': ('The project waits for {n} answer from you.', 'The project waits for {n} answers from you.'),
        'hero-cta': 'See what waits for you',
        'hero-free': 'Nothing waits for you today. The agent carries on with the plan.',
        'here': 'you are here',
        'sg-deadline': 'Deadline', 'sg-ontime': 'On plan', 'sg-ahead': 'Ahead', 'sg-margin': 'Within the margin',
        'sg-attention': 'Needs attention', 'sg-range': 'It may fall between {low} and {high}.',
        'sg-deadline-l': 'See what moved the deadline',
        'sg-scope': 'Scope', 'sg-lag': 'Change not recorded', 'sg-grew': 'Grew {p}%', 'sg-steady': 'Under control',
        'sg-scope-same': 'No change since the start, on {date}.',
        'sg-scope-changed': ('There were {start} at the start. {n} change recorded since.',
                             'There were {start} at the start. {n} changes recorded since.'),
        'sg-scope-l': 'See the scope and its changes',
        'sg-cost': 'Cost', 'sg-cost-api': 'They would cost about {v} at API prices.',
        'sg-cost-per': '{v} per item done.', 'sg-cost-early': 'No item is done yet to divide them by.',
        'sg-cost-none': 'No session recorded yet.', 'sg-cost-l': 'See where the tokens went',
        'sg-trust': 'Trust', 'sg-toreview': 'Something to review', 'sg-good': 'Good',
        'sg-trust-text': 'Items done with nothing left to review.', 'sg-tests': 'Last tests: {v}.',
        'sg-tests-none': 'No test run recorded yet.', 'sg-trust-l': 'See what backs the quality',
        'sn-week': 'In the last 7 days', 'sn-visit': 'Since your last visit, on {date}',
        'sn-done': 'Items done', 'sn-scope': 'Changes of scope', 'sn-sessions': 'Sessions', 'sn-tokens': 'Tokens',

        'nw-title': 'Now', 'nw-session': 'last session of the agent: {date}, {time}',
        'nw-no-session': 'no session recorded yet',
        'nw-lede': 'The item the agent is working on and where it stands, the one finished just before it, and the one that follows.',
        'nw-done': 'Just done', 'nw-done-none': 'Nothing was finished yet.',
        'nw-waiting': ('In progress, {n} point waits for you', 'In progress, {n} points wait for you'),
        'nw-clear': 'In progress, nothing in the way', 'nw-of': 'Item {a} of {b} of the phase',
        'nw-since': 'since {date}', 'nw-where': 'Where it stands',
        'nw-s1': 'Started: the work on it began.', 'nw-s2': 'Partial: part of it already works.',
        'nw-s3': 'Done: checked, with nothing left to review.', 'nw-s-here': 'It is here now.', 'nw-s-past': 'Passed.',
        'nw-phase': 'Done in the phase', 'nw-last': 'Last session', 'nw-last-tokens': 'Its tokens',
        'nw-also': 'Also in progress:', 'nw-idle': 'No item is in progress right now',
        'nw-idle-phase': 'The phase in progress is {phase}.', 'nw-next': 'Right after',
        'nw-queue': 'Next in the queue', 'nw-back': 'Backlog that comes back in this phase',
        'nw-close': 'Close of the phase {phase}', 'nw-close-n': 'Nothing is left open in it',
        'nw-next-phase': 'Opens the next phase', 'nothing-next': 'Every phase is done.',
        'tn-title': 'Your turn', 'tn-count': ('{n} item', '{n} items'),
        'tn-lede': 'The agent carries on with everything that does not depend on you. These only move with your answer, and each brings a sentence ready to paste in the conversation.',
        'need-none': 'Nothing waits for you. The agent carries on with the plan.',
        'tn-fix': 'Fix before the merge',
        'need-review': ('The last review left {n} critical or high finding open',
                        'The last review left {n} critical or high findings open'),
        'tn-fix-text': 'The merge waits until they are fixed. The agent fixes them when asked.',
        'tn-fix-say': 'Fix the critical and high findings of the last review before the merge.',
        'tn-sec': 'Security',
        'need-security': ('{n} confirmed critical or high security finding is open',
                          '{n} confirmed critical or high security findings are open'),
        'tn-sec-text': 'Each one has a row in the backlog. Ask for the plan and the date of each fix.',
        'tn-sec-say': 'What is the plan for the critical and high security findings that are open?',
        'tn-confirm': 'Confirm · {id}, assumed by the agent on {date}',
        'tn-confirm-text': 'The agent settled it because nothing said otherwise. It stands until you confirm it or replace it.',
        'tn-confirm-say': 'I confirm decision {id}.',
        'wk-title': 'The work',
        'wk-lede': 'From left to right, time passes: what is done, what the agent is doing now, and the queue of what comes after.',
        'wk-done': 'Done', 'wk-done-k': 'the latest first', 'wk-phase-done': 'Phase {phase} closed',
        'wk-see-map': 'See everything on the map of the scope',
        'prs': 'Recent pull requests', 'prs-from': 'from {source}',
        'wk-none-open': 'No item of this phase is open right now.', 'wk-items': 'Items done',
        'wk-estimate': 'Estimate', 'wk-back': 'Backlog to close', 'wk-next-is': 'The next one is {phase}.',
        'wk-next': 'Next', 'wk-next-k': 'in the order they will be done',
        'wk-more': ('and {n} more after these', 'and {n} more after these'),

        'sv-h': ('The agreed scope has {n_items} in {n} phase.', 'The agreed scope has {n_items} in {n} phases.'),
        'range': '{a} to {b}',
        'sv-h-changed': ('It started with {start} and changed {n} time.', 'It started with {start} and changed {n} times.'),
        'sv-h-same': 'It has not changed since the start.',
        'dl-title': 'What was agreed', 'dl-k': 'in the words of <span class="lc">docs/goals.md</span>',
        'dl-sentence': 'The project in one sentence', 'dl-target': 'What "done" means',
        'dl-rules': 'The rules of the target', 'tracks': 'By track', 'dl-read': 'Read the whole page of goals',
        'dl-out': 'Stays out', 'dl-out-none': 'Nothing was left out of the scope so far.',
        'dl-out-note': 'Saying what stays out protects the deadline. A new request that falls here becomes a decision of scope, with its price, never hidden work.',
        'dl-na': ('{n} other row does not apply to this project.', '{n} other rows do not apply to this project.'),
        'mp-title': 'Map of the scope', 'mp-tag': 'cited in a decision', 'mp-loose': 'No phase',
        'mp-loose-h': 'Items without a phase of the roadmap',
        'lg-title': 'Changes of scope', 'lg-count': ('{n} change', '{n} changes'), 'lg-balance': 'balance in items: {n}',
        'lg-lede': 'Every change to what was agreed has a price in items, in days and in tokens. The statement records each one: what changed, who proposed it and what it cost or saved.',
        'g-title': 'Scope and work done, in items', 'g-scope': 'Scope', 'g-done': 'Done', 'g-fc': 'Forecast',
        'g-read': 'How to read it',
        'g-read-1': 'The solid line is the scope. It goes up when something comes in, down when something goes out, and each circle is a row of the statement below.',
        'g-read-2': 'The green area is what is done. The distance up to the line is what is left.',
        'g-read-3': 'The blue fan is the forecast: from the earliest to the latest day the work may end.',
        'forecast': 'Forecast', 'fc-plan': 'Plan of {date}: {low} to {high}, likely {likely}.',
        'fc-now': 'Today: {low} to {high}, likely {likely}. {left}% of the estimated work is left.',
        'fc-note': 'A forecast, not a commitment: phases done count whole, phases in progress count by their share of items done.',
        'g-plan': 'plan {date}', 'g-forecast': 'forecast {date}', 'g-both': 'plan and forecast {date}', 'g-today': 'today',
        'g-left': ('{n} left', '{n} left'),
        'g-aria': ('The scope started at {start} items, changed {n} time and stands at {scope}. {done} are done and {left} are left. The forecast to finish is {date}.',
                   'The scope started at {start} items, changed {n} times and stands at {scope}. {done} are done and {left} are left. The forecast to finish is {date}.'),
        'lg-n': 'No.', 'date': 'Date', 'lg-what': 'Change and reason', 'lg-by': 'Who proposed', 'lg-items': 'Items',
        'lg-days': 'Deadline', 'lg-tokens': 'Tokens', 'lg-scope': 'Scope',
        'lg-start': 'Starting scope', 'lg-start-text': 'The starting point, as the plan was first recorded.',
        'lg-unknown': 'Change from before the statement',
        'lg-unknown-text': 'The history shows the scope changed that day; the reason was not recorded.',
        'by-maker': 'You', 'by-agent': 'The agent', 'lg-swap': 'swap',
        'lg-lag': 'The scope changed and the reason is not recorded yet',
        'lg-lag-text': 'The agent records it with its price before the set of tasks closes.',
        'lg-sum': ('Balance, after {n} change', 'Balance, after {n} changes'),
        'lg-note': 'Days are the estimate the agent gave when the change was recorded. Tokens are an estimate too: what an item had cost until that day, times the items added or cut.',
        'lg-others': ('{n} other decision did not move the scope and is in the decision log.',
                      '{n} other decisions did not move the scope and are in the decision log.'),
        'lg-ask-k': 'Before you approve a change, ask the agent',
        'lg-ask-text': 'A change costs least before the phase it belongs to starts.',
        'lg-ask': 'What does this cost in days and in tokens? And does anything already done have to be redone?',
        'bl-title': 'Left for later', 'bl-open': ('{n} open', '{n} open'), 'bl-done': ('{n} done', '{n} done'),
        'bl-dropped': ('{n} dropped', '{n} dropped'),
        'bl-lede': 'This is the backlog: what a set of tasks left undone, with the reason and the phase it comes back in. A phase only closes when its rows are done, or moved with your knowledge.',
        'no-backlog': 'Nothing open.', 'item': 'Item', 'bl-from': 'Where it came from', 'from-to': 'From, to',
        'reason': 'Reason', 'bl-back': 'Come back in {phase}', 'bl-end': 'Come back at the end of their phase',
        'bl-end-of': 'end of the phase',
        'bl-dropped-list': ('See the {n} row dropped, with its reason', 'See the {n} rows dropped, with their reasons'),
        'items': 'Every item',
        'items-lede': 'The whole inventory, the rows out of scope included. Filter by track, phase or state, or search a word.',
        'all': 'All', 'search': 'Search', 'track': 'Track', 'area': 'Area', 'id': 'Id', 'phase': 'Phase',
        'status': 'Status', 'no-js': 'The list needs JavaScript. The same data is in docs/inventory.',

        'ch-h': ('The project used {tokens} tokens in {n} session.', 'The project used {tokens} tokens in {n} sessions.'),
        'ch-per': 'That is about {v} per item done.', 'ch-since': 'since {date}',
        'ch-none': 'No session of the agent was recorded yet. The cost shows here after the first one.',
        'ct-title': 'Cost and tokens', 'ct-k': 'from {date} until today',
        'ct-lede': 'Tokens are the unit the plan of the agent counts: everything it reads and writes.',
        'ct-used': 'Tokens used', 'ct-api': 'Value at API prices',
        'ct-api-note': 'What the same tokens would cost outside a plan. Pro and Max plans do not bill it.',
        'ct-per': 'Per item done', 'ct-per-note': 'All the tokens divided by the items done.',
        'ct-weeks': 'Tokens per week', 'ct-weeks-k': 'last {n} weeks',
        'sp-title': 'Where the tokens went',
        'sp-build': 'Building', 'sp-build-d': 'steps in which the agent wrote or changed files',
        'sp-check': 'Checking', 'sp-check-d': 'steps in which it ran the tests',
        'sp-fix': 'Fixing', 'sp-fix-d': 'changes made while the last tests were failing',
        'sp-plan': 'Reading and planning', 'sp-plan-d': 'everything else: reading the project, planning, talking to you',
        'sp-unmeasured': ('{n} session has no split: it is older than this measure, or of an agent that does not log it.',
                          '{n} sessions have no split: they are older than this measure, or of an agent that does not log it.'),
        'sp-none': 'Not measured yet: it shows from the next sessions of Claude Code on.',
        'lf-title': 'What is left to spend', 'lf-k': ('{n} item until the end', '{n} items until the end'),
        'lf-finish': 'To finish the scope of today',
        'lf-range': 'Between {low} and {high} tokens, with the same margin as the deadline of the plan.',
        'lf-usd': 'About {v} at API prices.',
        'lf-note': ('An estimate: {n} item left, at the {per} each item done has cost so far.',
                    'An estimate: {n} items left, at the {per} each item done has cost so far.'),
        'lf-done': 'Nothing is left: every item in scope is done.',
        'lf-early': 'There is no basis for an estimate yet: it takes one item done and one session recorded.',
        'lf-tasks': 'The tasks that cost the most', 'lf-tasks-note': 'A task is the git branch the session worked on.',
        'tr-title': 'Trust', 'tr-k': 'what stands behind an item called done',
        'tr-lede': 'Five layers stand between the agent saying "done" and you counting on it.',
        'tr-1': '1 · Automatic tests', 'tr-1-note': '{a} of {b} sessions that ran tests ended with them passing.',
        'tr-2': '2 · Code review', 'tr-2-note': 'In the last 30 days, {p}% of the files planned were read.',
        'tr-2-none': 'No review recorded in the last 30 days.', 'tr-3': '3 · Security',
        'tr-4': '4 · Done, to review', 'tr-4-none': 'Nothing done waits for a second look.',
        'tr-5': '5 · Evidence', 'tr-5-note': 'Items done that point to a test, a parity document or a capture.',
        'tr-5-legacy': ('{n} was done before the check and has none yet.', '{n} were done before the check and have none yet.'),
        'tr-5-missing': ('{n} item done shows nothing that it works.', '{n} items done show nothing that they work.'),
        'tr-5-none': 'The check of evidence has not run yet.',
        'rk-title': 'Risks on the radar', 'rk-count': ('{n} risk', '{n} risks'),
        'rk-lede': 'What the records show could get in the way, and what to do about each.',
        'rk-none': 'Nothing on the radar today.', 'rk-do': 'What to do',
        'rk-late': ('The forecast is {n} day later than the plan', 'The forecast is {n} days later than the plan'),
        'rk-late-why': 'That is more than the margin the plan itself had.',
        'rk-late-do': 'Cut or postpone an item of the phase in progress, or accept the new date.',
        'rk-scope': 'The scope grew {p}% since the start',
        'rk-scope-why': 'Each item that comes in pushes the deadline and the cost.',
        'rk-scope-do': 'Send new ideas to the backlog until the phase in progress closes.',
        'rk-lag-why': 'Without the reason and the price, the statement of the scope stops telling the story.',
        'rk-lag-do': 'Ask the agent to record the change of scope.',
        'rk-assumed': ('{n} decision assumed by the agent has waited for you for more than a week',
                       '{n} decisions assumed by the agent have waited for you for more than a week'),
        'rk-assumed-why': 'Work keeps being built on top of what was assumed.',
        'rk-assumed-do': 'Confirm or replace each one in Your turn.',
        'rk-tests': 'The last tests failed', 'rk-tests-why': 'What is built after them stands on something broken.',
        'rk-tests-do': 'Ask the agent what failed before it goes on.',
        'rk-shortcuts': ('{n} deliberate shortcut does not say when to revisit it',
                         '{n} deliberate shortcuts do not say when to revisit them'),
        'rk-shortcuts-why': 'A shortcut without a trigger tends to stay for good.',
        'rk-shortcuts-do': 'Ask the agent for the trigger of each one.',
        'rk-backlog': ('{n} backlog row has to close before the phase does', '{n} backlog rows have to close before the phase does'),
        'rk-backlog-why': 'A phase only closes with its backlog at zero.',
        'rk-backlog-do': 'Nothing now. It is here so that it does not come as a surprise.',
        'rk-audit': 'No security audit yet', 'rk-audit-why': 'A phase is already done and no full audit ran.',
        'rk-audit-do': 'Ask the agent for a security audit.',

        'w-title': 'How the agent worked', 'w-sub': 'last {n} days',
        'w-active-days': 'Active days', 'w-of-days': '{p}% of the last {n} days', 'w-streak': 'Streak',
        'w-streak-n': 'days in a row up to today', 'w-busiest': 'Busiest day', 'w-longest': 'Longest session',
        'w-avg-c': 'Average per session', 'w-time': 'Agent time', 'w-avg': 'average {m} min a session',
        'w-tokens': 'Tokens', 'w-out': 'output {o}, {t} turns', 'w-reuse': 'Code reuse',
        'w-reuse-n': '{r} functions reused, {n} new',
        'w-cost-note': 'The dollar value is what the same tokens would cost at API prices: Pro and Max plans do not bill it, and sessions without a price (Codex) are left out. show_cost = false in config.toml hides it.',
        'w-tests-none': 'no test run recorded', 'w-task': 'Task', 'w-time-c': 'Time', 'w-reuse-c': 'Reuse',
        'w-tests-c': 'Tests', 'w-none': 'No session recorded yet. Claude Code and Codex record one at the end of every turn.',
        'w-note': 'Recorded at the end of each Claude Code and Codex session (docs/dashboard/sessions.tsv). Other agents do not appear here, but their shortcuts are in the ledger below.',
        't-pass': '{n} passed', 't-fail': '{n} failed', 't-stale': 'no test since the change', 't-none': 'not run',
        'd-title': 'Deliberate shortcuts', 'd-count': ('{n} shortcut', '{n} shortcuts'),
        'd-lead': 'Marked <code>shortcut:</code> in the code: <b>{n}</b>.',
        'd-missing': ' <b class="bad">Without a trigger to revisit them: {n}.</b>',
        'd-none': 'No shortcut in the code.', 'd-where': 'Where', 'd-what': 'What was simplified',
        'd-when': 'When to revisit', 'd-no-trigger': 'no trigger',
        'r-title': 'Code review', 'r-sub': 'last {n} days',
        'r-lead': 'Each pull request is reviewed twice: by the agent before it opens it, and by the CI before the merge. Every review counts the files it should read and the ones it read.',
        'r-count': 'Reviews', 'r-count-n': '{ci} in the CI, {local} by the agent',
        'r-cov': 'Average coverage', 'r-cov-n': 'files reviewed of those planned',
        'r-open': 'Critical or high open', 'r-open-n': 'in the last review; they block the merge',
        'r-use': 'Findings acted on', 'r-use-n': 'fixed or deferred, of those settled by the agent',
        'r-beh': 'Behaviour changes', 'r-beh-n': 'workflows that work differently, even when intended',
        'r-by-sev': 'Findings by severity', 'r-outcome': 'What became of them', 'r-per-week': 'Findings per week',
        'r-by-cat': 'By category', 'r-cat': 'Category', 'r-total': 'Total', 'r-share': 'Share',
        'r-latest': 'Latest reviews', 'r-pr': 'Pull request', 'r-where': 'Where', 'r-files': 'Files',
        'r-cov-c': 'Coverage', 'r-beh-c': 'Behaviour', 'r-verdict': 'Verdict',
        'r-ci': 'CI', 'r-local': 'Agent', 'r-blocked': 'blocked', 'r-notes': 'passed, with points',
        'r-pass': 'passed', 'r-fixed-all': 'fixed',
        'o-fixed': 'Fixed', 'o-deferred': 'Deferred to the backlog', 'o-dismissed': 'Dismissed (false positive)',
        'o-open': 'Open',
        'c-bug': 'Bug', 'c-security': 'Security', 'c-performance': 'Performance', 'c-maintainability': 'Maintainability',
        'c-test': 'Test', 'c-style': 'Style', 'c-documentation': 'Documentation', 'c-other': 'Other',
        'r-none': 'No review recorded yet. The agent records one before each pull request (scripts/review.py record).',
        'r-note': 'C·H·M·L = critical, high, medium and low findings. Source: docs/dashboard/reviews.tsv.',
        's-title': 'Security', 's-sub': 'the audit of each phase and the review of each change',
        's-kpi-open': ('{n} {sev} open', '{n} {sev} open'), 's-kpi-none': 'nothing open',
        's-kpi-note': '{nv} to validate · days since the audit: {d}', 's-kpi-never': 'no audit yet',
        's-open': 'Confirmed findings open', 's-nv': 'To validate', 's-nv-note': 'suspicions, with the fact left to check',
        's-fixed': 'Fixed', 's-fix-time': 'average days until fixed: {n}', 's-cov': 'Coverage of the last audit',
        's-cov-note': 'attack points checked', 's-last': 'Last audit', 's-last-note': '{profile}, {moment} · commits since: {c}',
        's-never': 'No full audit yet. It runs when a phase closes.', 's-by-sev': 'Open, by severity',
        's-open-list': 'Open findings', 's-class': 'Attack class', 's-sev': 'Severity', 's-backlog': 'Backlog row',
        's-found': 'Found', 's-audits': 'Audits', 's-when': 'When', 's-profile': 'Depth', 's-scope': 'Reach',
        's-cov-c': 'Coverage', 's-conf-c': 'Confirmed', 's-nv-c': 'To validate', 's-rej-c': 'Rejected',
        's-report': 'Report', 's-open-report': 'Open the report',
        's-prs': 'In the pull requests', 's-prs-text': 'Security findings in the last 30 days: {n}. Fixed before the merge: {f}. To validate: {nv}.',
        's-prs-none': 'No security finding in a pull request in the last 30 days.',
        's-none': 'Nothing open.',
        's-note': 'Only the class, the place and the severity are shown: the full account of each finding stays outside the repository, so that a flaw is not exposed before it is fixed.',
        'sev-critical': 'Critical', 'sev-high': 'High', 'sev-medium': 'Medium', 'sev-low': 'Low', 'sev-info': 'Info',
        'sev-nv': 'To validate', 'sev-word': {'critical': 'critical', 'high': 'high', 'medium': 'medium', 'low': 'low', 'info': 'info'},
        'p-quick': 'Quick', 'p-standard': 'Standard', 'p-deep': 'Deep',
        'sc-full': 'Whole repository', 'sc-changes': 'Changes since the last', 'sc-paths': 'Named paths',
        'm-adoption': 'Kit adopted', 'm-asked': 'Asked', 'm-phase': 'Close of {p}',
        'a-complete': 'Complete', 'a-incomplete': 'Incomplete',
        'wd-title': 'Words of this dashboard', 'wd-count': ('{n} term, without jargon', '{n} terms, without jargon'),
        'words': [
            ('Item', 'One thing the project delivers, a row of the inventory. It is done only when it was checked and nothing asks for a second look.'),
            ('Phase', 'A stretch of the plan, with its items and an estimate in days. One closes before the next opens.'),
            ('Scope', 'Everything that was agreed to be built. What stays out is written down too, with its reason.'),
            ('Backlog', 'What a set of tasks left undone, with its reason and the phase it comes back in.'),
            ('Assumed decision', 'A choice the agent made because nothing said otherwise. It stands until you confirm it or replace it.'),
            ('Token', 'The unit the plan of the agent counts: a piece of a word that it read or wrote.'),
            ('Forecast', 'The likely day the work ends: today plus the share of the plan that is left. It is not a commitment.'),
            ('Deliberate shortcut', 'A simpler solution the agent chose on purpose, marked in the code with the moment to revisit it.'),
        ],
        'word-api': ('Value at API prices', 'What the same tokens would cost paid one by one, outside a plan. Pro and Max plans do not bill it.'),
        'sources': 'Sources: <code>docs/goals.md</code>, <code>docs/inventory</code>, <code>docs/roadmap.md</code>, <code>docs/decisions.md</code>, <code>docs/backlog</code> and <code>docs/dashboard</code>. Generated by <code>scripts/dashboard.py</code>.',
        'credits': 'The session metrics, code reuse and the ledger of shortcuts of this page adapt <a href="https://github.com/DietrichGebert/ponytail">ponytail</a> by Dietrich Gebert (MIT licence).',
        'credits-review': 'The code review and its metrics adapt <a href="https://github.com/alibaba/open-code-review">open-code-review</a> by Alibaba (Apache License 2.0).',
        'credits-security': 'The security audit adapts <a href="https://github.com/cloudflare/security-audit-skill">security-audit</a> by Cloudflare (MIT licence).',
        'credits-skills': 'The interview of the maker, the prototype, the diagnosis of bugs and the setup wizard adapt <a href="https://github.com/mattpocock/skills">mattpocock/skills</a> by Matt Pocock (MIT licence).',
        'credits-kit': 'Made from <a href="https://github.com/brahm/project-kit">Project Kit</a>, conceived by <a href="https://github.com/brahm">Wagner Brahm</a>.',
        'months': ['January', 'February', 'March', 'April', 'May', 'June', 'July', 'August',
                   'September', 'October', 'November', 'December'],
        'long-date': '{d} {month} {y}', 'short-date': '{mon} {d}', 'decimal': '.', 'html-lang': 'en',
        'tok-m': 'M', 'tok-k': 'k', 'usd': '${v}',
    },
    'pt-BR': {
        'done': 'Pronto', 'review': 'Pronto, a rever', 'partial': 'Parcial', 'started': 'Iniciado',
        'missing': 'Por fazer', 'out': 'Fora do escopo', 'na': 'Não se aplica',
        'not-started': 'Não iniciada', 'in-progress': 'Em andamento', 'paused': 'Pausada', 'phase-done': 'Concluída',
        'n-items': ('{n} item', '{n} itens'), 'n-done': ('{n} pronto', '{n} prontos'),
        'n-review': ('{n} a rever', '{n} a rever'), 'n-doing': ('{n} em andamento', '{n} em andamento'),
        'n-todo': ('{n} por fazer', '{n} por fazer'), 'n-out': ('{n} fora do escopo', '{n} fora do escopo'),
        'n-days': ('{n} dia', '{n} dias'), 'n-sessions': ('{n} sessão', '{n} sessões'),
        'n-reviews': ('{n} revisão', '{n} revisões'), 'n-rows': ('{n} linha', '{n} linhas'),
        'and-more': ('e mais {n}', 'e mais {n}'), 'more-items': ('mais {n} item', 'mais {n} itens'),
        'of': '{a} de {b}', 'of-word': 'de',
        'views': 'Visões do painel', 'v-today': 'Hoje', 'v-scope': 'Escopo e decisões',
        'v-cost': 'Custo e confiança', 'in-view': 'Nesta visão',
        'theme': 'Tema', 'theme-auto': 'automático', 'theme-light': 'claro', 'theme-dark': 'escuro',
        'copy': 'Copiar frase', 'copy-q': 'Copiar pergunta', 'copied': 'Copiado',

        'hero-phase': 'Fase {n} de {total} · {name}', 'no-current': 'Nenhuma fase em andamento',
        'stamp': 'atualizado em {date} · commit {commit}',
        'h-well': 'O projeto vai bem.', 'h-attention': 'O projeto pede atenção.',
        'h-starting': 'O projeto está começando.', 'h-done': 'O projeto está concluído.',
        'h-all': ('O {n} item do escopo está pronto.', 'Os {n} itens do escopo estão prontos.'),
        'h-count': ('{done} de {n} item do escopo está pronto', '{done} de {n} itens do escopo estão prontos'),
        'h-forecast': ' e o trabalho deve terminar em {date}, {slip}.',
        'fc-same': 'igual ao plano',
        'fc-later': ('{n} dia depois do plano', '{n} dias depois do plano'),
        'fc-earlier': ('{n} dia antes do plano', '{n} dias antes do plano'),
        'hero-need': ('O projeto espera {n} resposta sua.', 'O projeto espera {n} respostas suas.'),
        'hero-cta': 'Ver o que espera por você',
        'hero-free': 'Nada espera por você hoje. O agente segue com o plano.',
        'here': 'você está aqui',
        'sg-deadline': 'Prazo', 'sg-ontime': 'No plano', 'sg-ahead': 'Adiantado', 'sg-margin': 'Dentro da margem',
        'sg-attention': 'Pede atenção', 'sg-range': 'Pode variar de {low} a {high}.',
        'sg-deadline-l': 'Ver o que mexeu no prazo',
        'sg-scope': 'Escopo', 'sg-lag': 'Mudança sem registro', 'sg-grew': 'Cresceu {p}%', 'sg-steady': 'Sob controle',
        'sg-scope-same': 'Sem mudanças desde o começo, em {date}.',
        'sg-scope-changed': ('Eram {start} no começo. {n} mudança registrada desde então.',
                             'Eram {start} no começo. {n} mudanças registradas desde então.'),
        'sg-scope-l': 'Ver o escopo e as mudanças',
        'sg-cost': 'Custo', 'sg-cost-api': 'Valeriam cerca de {v} a preço de API.',
        'sg-cost-per': '{v} por item pronto.', 'sg-cost-early': 'Ainda não há item pronto para dividir.',
        'sg-cost-none': 'Nenhuma sessão registrada ainda.', 'sg-cost-l': 'Ver para onde os tokens foram',
        'sg-trust': 'Confiança', 'sg-toreview': 'Há o que rever', 'sg-good': 'Boa',
        'sg-trust-text': 'Itens prontos sem nada a rever.', 'sg-tests': 'Últimos testes: {v}.',
        'sg-tests-none': 'Nenhum teste registrado ainda.', 'sg-trust-l': 'Ver o que garante a qualidade',
        'sn-week': 'Nos últimos 7 dias', 'sn-visit': 'Desde a sua última visita, em {date}',
        'sn-done': 'Itens prontos', 'sn-scope': 'Mudanças de escopo', 'sn-sessions': 'Sessões', 'sn-tokens': 'Tokens',

        'nw-title': 'Agora', 'nw-session': 'última sessão do agente: {date}, {time}',
        'nw-no-session': 'nenhuma sessão registrada ainda',
        'nw-lede': 'O item em que o agente trabalha e em que ponto está, o que ficou pronto logo antes e o que vem em seguida.',
        'nw-done': 'Acabou de ser feito', 'nw-done-none': 'Nada foi concluído ainda.',
        'nw-waiting': ('Em andamento, {n} ponto espera por você', 'Em andamento, {n} pontos esperam por você'),
        'nw-clear': 'Em andamento, sem impedimentos', 'nw-of': 'Item {a} de {b} da fase',
        'nw-since': 'desde {date}', 'nw-where': 'Em que ponto está',
        'nw-s1': 'Iniciado: o trabalho nele começou.', 'nw-s2': 'Parcial: uma parte já funciona.',
        'nw-s3': 'Pronto: verificado e sem nada a rever.', 'nw-s-here': 'Está aqui agora.', 'nw-s-past': 'Já passou.',
        'nw-phase': 'Prontos na fase', 'nw-last': 'Última sessão', 'nw-last-tokens': 'Tokens dela',
        'nw-also': 'Também em andamento:', 'nw-idle': 'Nenhum item em andamento agora',
        'nw-idle-phase': 'A fase em andamento é {phase}.', 'nw-next': 'Logo em seguida',
        'nw-queue': 'Próximo da fila', 'nw-back': 'Pendência que volta nesta fase',
        'nw-close': 'Fechamento da fase {phase}', 'nw-close-n': 'Não resta nada aberto nela',
        'nw-next-phase': 'Abre a próxima fase', 'nothing-next': 'Todas as fases estão concluídas.',
        'tn-title': 'Sua vez', 'tn-count': ('{n} item', '{n} itens'),
        'tn-lede': 'O agente segue com tudo o que não depende de você. Estes só andam com a sua resposta, e cada um traz uma frase pronta para colar na conversa.',
        'need-none': 'Nada espera por você. O agente segue com o plano.',
        'tn-fix': 'Corrigir antes do merge',
        'need-review': ('A última revisão deixou {n} achado crítico ou alto em aberto',
                        'A última revisão deixou {n} achados críticos ou altos em aberto'),
        'tn-fix-text': 'O merge espera a correção. O agente corrige quando você pedir.',
        'tn-fix-say': 'Corrija os achados críticos e altos da última revisão antes do merge.',
        'tn-sec': 'Segurança',
        'need-security': ('{n} achado de segurança crítico ou alto está confirmado e em aberto',
                          '{n} achados de segurança críticos ou altos estão confirmados e em aberto'),
        'tn-sec-text': 'Cada um tem uma linha nas pendências. Peça o plano e a data de cada correção.',
        'tn-sec-say': 'Qual é o plano para os achados de segurança críticos e altos em aberto?',
        'tn-confirm': 'Confirmar · {id}, assumida pelo agente em {date}',
        'tn-confirm-text': 'O agente decidiu porque nada dizia o contrário. Vale até você confirmar ou trocar.',
        'tn-confirm-say': 'Confirmo a decisão {id}.',
        'wk-title': 'O trabalho',
        'wk-lede': 'Da esquerda para a direita, o tempo passa: o que já ficou pronto, o que o agente faz agora e a fila do que vem depois.',
        'wk-done': 'Feito', 'wk-done-k': 'os mais recentes primeiro', 'wk-phase-done': 'Fase {phase} concluída',
        'wk-see-map': 'Ver tudo no mapa do escopo',
        'prs': 'Pull requests recentes', 'prs-from': 'do {source}',
        'wk-none-open': 'Nenhum item desta fase está aberto agora.', 'wk-items': 'Itens prontos',
        'wk-estimate': 'Estimativa', 'wk-back': 'Pendências a fechar', 'wk-next-is': 'A próxima é {phase}.',
        'wk-next': 'A seguir', 'wk-next-k': 'na ordem em que serão feitos',
        'wk-more': ('e mais {n} depois destes', 'e mais {n} depois destes'),

        'sv-h': ('O combinado tem {n_items} em {n} fase.', 'O combinado tem {n_items} em {n} fases.'),
        'range': '{a} a {b}',
        'sv-h-changed': ('Começou com {start} e mudou {n} vez.', 'Começou com {start} e mudou {n} vezes.'),
        'sv-h-same': 'Não mudou desde o começo.',
        'dl-title': 'O combinado', 'dl-k': 'nas palavras de <span class="lc">docs/goals.md</span>',
        'dl-sentence': 'O projeto em uma frase', 'dl-target': 'O que quer dizer "pronto"',
        'dl-rules': 'As regras do alvo', 'tracks': 'Por frente', 'dl-read': 'Ler a página completa de objetivos',
        'dl-out': 'Fica de fora', 'dl-out-none': 'Nada ficou de fora do escopo até agora.',
        'dl-out-note': 'Dizer o que fica de fora protege o prazo. Um pedido novo que caia aqui vira decisão de escopo, com o seu preço, nunca trabalho escondido.',
        'dl-na': ('Outra {n} linha não se aplica a este projeto.', 'Outras {n} linhas não se aplicam a este projeto.'),
        'mp-title': 'Mapa do escopo', 'mp-tag': 'citado em uma decisão', 'mp-loose': 'Sem fase',
        'mp-loose-h': 'Itens sem fase do roadmap',
        'lg-title': 'Mudanças de escopo', 'lg-count': ('{n} mudança', '{n} mudanças'), 'lg-balance': 'saldo em itens: {n}',
        'lg-lede': 'Toda mudança no combinado tem um preço em itens, em prazo e em tokens. O extrato registra cada uma: o que mudou, quem propôs e quanto custou ou poupou.',
        'g-title': 'Escopo e trabalho feito, em itens', 'g-scope': 'Escopo', 'g-done': 'Feito', 'g-fc': 'Previsão',
        'g-read': 'Como ler',
        'g-read-1': 'A linha contínua é o escopo. Sobe quando algo entra, desce quando algo sai, e cada círculo é uma linha do extrato abaixo.',
        'g-read-2': 'A área verde é o que já está pronto. A distância até a linha é o que falta.',
        'g-read-3': 'O leque azul é a previsão: do dia mais cedo ao mais tarde em que o trabalho pode terminar.',
        'forecast': 'Previsão', 'fc-plan': 'Plano de {date}: de {low} a {high}, provável {likely}.',
        'fc-now': 'Hoje: de {low} a {high}, provável {likely}. Faltam {left}% do trabalho estimado.',
        'fc-note': 'Uma estimativa, não um compromisso: fases concluídas contam inteiras, fases em andamento contam pela parte dos itens prontos.',
        'g-plan': 'plano {date}', 'g-forecast': 'previsão {date}', 'g-both': 'plano e previsão {date}', 'g-today': 'hoje',
        'g-left': ('falta {n}', 'faltam {n}'),
        'g-aria': ('O escopo começou em {start} itens, mudou {n} vez e está em {scope}. {done} estão prontos e faltam {left}. A previsão de término é {date}.',
                   'O escopo começou em {start} itens, mudou {n} vezes e está em {scope}. {done} estão prontos e faltam {left}. A previsão de término é {date}.'),
        'lg-n': 'Nº', 'date': 'Data', 'lg-what': 'Mudança e motivo', 'lg-by': 'Quem propôs', 'lg-items': 'Itens',
        'lg-days': 'Prazo', 'lg-tokens': 'Tokens', 'lg-scope': 'Escopo',
        'lg-start': 'Escopo inicial', 'lg-start-text': 'O ponto de partida, como o plano foi registrado pela primeira vez.',
        'lg-unknown': 'Mudança anterior ao extrato',
        'lg-unknown-text': 'O histórico mostra que o escopo mudou nesse dia; o motivo não foi registrado.',
        'by-maker': 'Você', 'by-agent': 'O agente', 'lg-swap': 'troca',
        'lg-lag': 'O escopo mudou e o motivo ainda não foi registrado',
        'lg-lag-text': 'O agente registra com o preço antes de fechar o conjunto de tarefas.',
        'lg-sum': ('Saldo, depois de {n} mudança', 'Saldo, depois de {n} mudanças'),
        'lg-note': 'Os dias são a estimativa que o agente deu ao registrar a mudança. Os tokens também são estimativa: o que um item tinha custado até aquele dia, vezes os itens incluídos ou cortados.',
        'lg-others': ('Outra {n} decisão não mexeu no escopo e está no registro de decisões.',
                      'Outras {n} decisões não mexeram no escopo e estão no registro de decisões.'),
        'lg-ask-k': 'Antes de aprovar uma mudança, pergunte ao agente',
        'lg-ask-text': 'Uma mudança custa menos antes de a fase dela começar.',
        'lg-ask': 'Quanto isso custa em prazo e em tokens? E o que já está pronto precisa ser refeito?',
        'bl-title': 'O que ficou para depois', 'bl-open': ('{n} aberta', '{n} abertas'), 'bl-done': ('{n} feita', '{n} feitas'),
        'bl-dropped': ('{n} descartada', '{n} descartadas'),
        'bl-lede': 'É o que se costuma chamar de backlog: o que um conjunto de tarefas deixou sem fazer, com o motivo e a fase em que volta. Uma fase só fecha quando as pendências dela estão feitas, ou foram movidas com o seu conhecimento.',
        'no-backlog': 'Nada aberto.', 'item': 'Item', 'bl-from': 'De onde veio', 'from-to': 'De, para',
        'reason': 'Motivo', 'bl-back': 'Voltam em {phase}', 'bl-end': 'Voltam no fim da fase em que estão',
        'bl-end-of': 'fim da fase',
        'bl-dropped-list': ('Ver a {n} pendência descartada, com o motivo', 'Ver as {n} pendências descartadas, com os motivos'),
        'items': 'Todos os itens',
        'items-lede': 'O inventário inteiro, incluindo as linhas fora do escopo. Filtre por frente, fase ou situação, ou busque uma palavra.',
        'all': 'Todos', 'search': 'Buscar', 'track': 'Frente', 'area': 'Área', 'id': 'Id', 'phase': 'Fase',
        'status': 'Situação', 'no-js': 'A lista precisa de JavaScript. Os mesmos dados estão em docs/inventory.',

        'ch-h': ('O projeto usou {tokens} tokens em {n} sessão.', 'O projeto usou {tokens} tokens em {n} sessões.'),
        'ch-per': 'São cerca de {v} por item pronto.', 'ch-since': 'desde {date}',
        'ch-none': 'Nenhuma sessão do agente foi registrada ainda. O custo aparece aqui depois da primeira.',
        'ct-title': 'Custo e tokens', 'ct-k': 'de {date} até hoje',
        'ct-lede': 'Tokens são a unidade que o plano do agente conta: tudo o que ele lê e escreve.',
        'ct-used': 'Tokens usados', 'ct-api': 'Valor a preço de API',
        'ct-api-note': 'O que os mesmos tokens custariam fora de um plano. Os planos Pro e Max não cobram esse valor.',
        'ct-per': 'Por item pronto', 'ct-per-note': 'Todos os tokens divididos pelos itens prontos.',
        'ct-weeks': 'Tokens por semana', 'ct-weeks-k': 'últimas {n} semanas',
        'sp-title': 'Para onde os tokens foram',
        'sp-build': 'Construir', 'sp-build-d': 'passos em que o agente escreveu ou mudou arquivos',
        'sp-check': 'Verificar', 'sp-check-d': 'passos em que rodou os testes',
        'sp-fix': 'Corrigir', 'sp-fix-d': 'mudanças feitas enquanto os últimos testes falhavam',
        'sp-plan': 'Ler e planejar', 'sp-plan-d': 'todo o resto: ler o projeto, planejar, conversar com você',
        'sp-unmeasured': ('{n} sessão não tem essa divisão: é anterior à medida, ou de um agente que não a registra.',
                          '{n} sessões não têm essa divisão: são anteriores à medida, ou de um agente que não a registra.'),
        'sp-none': 'Ainda sem medição: aparece a partir das próximas sessões do Claude Code.',
        'lf-title': 'Quanto falta gastar', 'lf-k': ('{n} item até o fim', '{n} itens até o fim'),
        'lf-finish': 'Para terminar o escopo de hoje',
        'lf-range': 'Entre {low} e {high} tokens, com a mesma margem do prazo do plano.',
        'lf-usd': 'Cerca de {v} a preço de API.',
        'lf-note': ('Uma estimativa: {n} item por fazer, aos {per} que cada item pronto custou até aqui.',
                    'Uma estimativa: {n} itens por fazer, aos {per} que cada item pronto custou até aqui.'),
        'lf-done': 'Não falta nada: todos os itens do escopo estão prontos.',
        'lf-early': 'Ainda não há base para estimar: é preciso um item pronto e uma sessão registrada.',
        'lf-tasks': 'As tarefas que mais custaram', 'lf-tasks-note': 'Uma tarefa é o ramo do git em que a sessão trabalhou.',
        'tr-title': 'Confiança', 'tr-k': 'o que garante que o pronto funciona',
        'tr-lede': 'Cinco camadas ficam entre o agente dizer "pronto" e você poder contar com isso.',
        'tr-1': '1 · Testes automáticos', 'tr-1-note': '{a} de {b} sessões que rodaram testes terminaram com eles passando.',
        'tr-2': '2 · Revisão de código', 'tr-2-note': 'Nos últimos 30 dias, {p}% dos arquivos previstos foram lidos.',
        'tr-2-none': 'Nenhuma revisão registrada nos últimos 30 dias.', 'tr-3': '3 · Segurança',
        'tr-4': '4 · Prontos a rever', 'tr-4-none': 'Nada pronto espera uma segunda olhada.',
        'tr-5': '5 · Evidência', 'tr-5-note': 'Itens prontos que apontam um teste, um documento de paridade ou uma captura.',
        'tr-5-legacy': ('{n} ficou pronto antes da verificação e ainda não tem.', '{n} ficaram prontos antes da verificação e ainda não têm.'),
        'tr-5-missing': ('{n} item pronto não mostra que funciona.', '{n} itens prontos não mostram que funcionam.'),
        'tr-5-none': 'A verificação de evidência ainda não rodou.',
        'rk-title': 'Riscos no radar', 'rk-count': ('{n} risco', '{n} riscos'),
        'rk-lede': 'O que os registros mostram que pode atrapalhar, e o que fazer em cada caso.',
        'rk-none': 'Nada no radar hoje.', 'rk-do': 'O que fazer',
        'rk-late': ('A previsão está {n} dia depois do plano', 'A previsão está {n} dias depois do plano'),
        'rk-late-why': 'É mais do que a margem que o próprio plano tinha.',
        'rk-late-do': 'Cortar ou adiar um item da fase em andamento, ou aceitar a nova data.',
        'rk-scope': 'O escopo cresceu {p}% desde o começo',
        'rk-scope-why': 'Cada item que entra empurra o prazo e o custo.',
        'rk-scope-do': 'Mandar ideias novas para as pendências até a fase em andamento fechar.',
        'rk-lag-why': 'Sem o motivo e o preço, o extrato do escopo deixa de contar a história.',
        'rk-lag-do': 'Pedir ao agente que registre a mudança de escopo.',
        'rk-assumed': ('{n} decisão assumida pelo agente espera por você há mais de uma semana',
                       '{n} decisões assumidas pelo agente esperam por você há mais de uma semana'),
        'rk-assumed-why': 'O trabalho continua sendo construído em cima do que foi assumido.',
        'rk-assumed-do': 'Confirmar ou trocar cada uma em Sua vez.',
        'rk-tests': 'Os últimos testes falharam', 'rk-tests-why': 'O que for construído depois deles se apoia em algo quebrado.',
        'rk-tests-do': 'Perguntar ao agente o que falhou antes de seguir.',
        'rk-shortcuts': ('{n} atalho deliberado não diz quando deve ser revisto',
                         '{n} atalhos deliberados não dizem quando devem ser revistos'),
        'rk-shortcuts-why': 'Um atalho sem gatilho tende a ficar para sempre.',
        'rk-shortcuts-do': 'Pedir ao agente o gatilho de cada um.',
        'rk-backlog': ('{n} pendência precisa fechar antes de a fase fechar', '{n} pendências precisam fechar antes de a fase fechar'),
        'rk-backlog-why': 'Uma fase só fecha com as pendências dela zeradas.',
        'rk-backlog-do': 'Nada agora. Está aqui para não virar surpresa.',
        'rk-audit': 'Nenhuma auditoria de segurança ainda', 'rk-audit-why': 'Já há fase concluída e nenhuma auditoria completa rodou.',
        'rk-audit-do': 'Pedir ao agente uma auditoria de segurança.',

        'w-title': 'Como o agente trabalhou', 'w-sub': 'últimos {n} dias',
        'w-active-days': 'Dias ativos', 'w-of-days': '{p}% dos últimos {n} dias', 'w-streak': 'Sequência',
        'w-streak-n': 'dias seguidos até hoje', 'w-busiest': 'Dia mais longo', 'w-longest': 'Sessão mais longa',
        'w-avg-c': 'Média por sessão', 'w-time': 'Tempo do agente', 'w-avg': 'média de {m} min por sessão',
        'w-tokens': 'Tokens', 'w-out': 'saída {o}, {t} turnos', 'w-reuse': 'Reuso de código',
        'w-reuse-n': '{r} funções reusadas, {n} novas',
        'w-cost-note': 'O valor em dólar é o que os mesmos tokens custariam a preço de API: os planos Pro e Max não cobram esse valor, e sessões sem preço (Codex) ficam de fora. show_cost = false no config.toml esconde.',
        'w-tests-none': 'nenhum teste registrado', 'w-task': 'Tarefa', 'w-time-c': 'Tempo', 'w-reuse-c': 'Reuso',
        'w-tests-c': 'Testes', 'w-none': 'Nenhuma sessão registrada ainda. O Claude Code e o Codex registram uma ao fim de cada turno.',
        'w-note': 'Registrado ao fim de cada sessão do Claude Code e do Codex (docs/dashboard/sessions.tsv). Outros agentes não aparecem aqui, mas seus atalhos estão na lista abaixo.',
        't-pass': '{n} passaram', 't-fail': '{n} falharam', 't-stale': 'sem teste após a mudança', 't-none': 'não rodou',
        'd-title': 'Atalhos deliberados', 'd-count': ('{n} atalho', '{n} atalhos'),
        'd-lead': 'Marcados com <code>shortcut:</code> no código: <b>{n}</b>.',
        'd-missing': ' <b class="bad">Sem gatilho para revisar: {n}.</b>',
        'd-none': 'Nenhum atalho no código.', 'd-where': 'Onde', 'd-what': 'O que foi simplificado',
        'd-when': 'Quando revisar', 'd-no-trigger': 'sem gatilho',
        'r-title': 'Revisão de código', 'r-sub': 'últimos {n} dias',
        'r-lead': 'Cada pull request é revisado duas vezes: pelo agente antes de abri-lo e pelo CI antes do merge. Toda revisão conta os arquivos que deveria ler e os que leu de fato.',
        'r-count': 'Revisões', 'r-count-n': '{ci} no CI, {local} pelo agente',
        'r-cov': 'Cobertura média', 'r-cov-n': 'arquivos revisados sobre os previstos',
        'r-open': 'Críticos ou altos em aberto', 'r-open-n': 'na última revisão; bloqueiam o merge',
        'r-use': 'Aproveitamento dos achados', 'r-use-n': 'corrigidos ou adiados, sobre os resolvidos pelo agente',
        'r-beh': 'Mudanças de comportamento', 'r-beh-n': 'fluxos que mudaram, mesmo os intencionais',
        'r-by-sev': 'Achados por severidade', 'r-outcome': 'O que aconteceu com eles', 'r-per-week': 'Achados por semana',
        'r-by-cat': 'Por categoria', 'r-cat': 'Categoria', 'r-total': 'Total', 'r-share': 'Parcela',
        'r-latest': 'Últimas revisões', 'r-pr': 'Pull request', 'r-where': 'Onde', 'r-files': 'Arquivos',
        'r-cov-c': 'Cobertura', 'r-beh-c': 'Comport.', 'r-verdict': 'Veredito',
        'r-ci': 'CI', 'r-local': 'Agente', 'r-blocked': 'bloqueado', 'r-notes': 'aprovado, com pontos',
        'r-pass': 'aprovado', 'r-fixed-all': 'corrigido',
        'o-fixed': 'Corrigidos', 'o-deferred': 'Adiados ao backlog', 'o-dismissed': 'Descartados (falso positivo)',
        'o-open': 'Abertos',
        'c-bug': 'Bug', 'c-security': 'Segurança', 'c-performance': 'Desempenho', 'c-maintainability': 'Manutenção',
        'c-test': 'Teste', 'c-style': 'Estilo', 'c-documentation': 'Documentação', 'c-other': 'Outro',
        'r-none': 'Nenhuma revisão registrada ainda. O agente registra uma antes de cada pull request (scripts/review.py record).',
        'r-note': 'C·A·M·B = achados críticos, altos, médios e baixos. Fonte: docs/dashboard/reviews.tsv.',
        's-title': 'Segurança', 's-sub': 'auditoria de cada fase e revisão de cada mudança',
        's-kpi-open': ('{n} {sev} aberto', '{n} de nível {sev} abertos'), 's-kpi-none': 'nada aberto',
        's-kpi-note': '{nv} a confirmar · dias desde a auditoria: {d}', 's-kpi-never': 'nenhuma auditoria ainda',
        's-open': 'Achados confirmados abertos', 's-nv': 'A confirmar', 's-nv-note': 'suspeitas com o fato que falta checar',
        's-fixed': 'Corrigidos', 's-fix-time': 'média de dias até corrigir: {n}', 's-cov': 'Cobertura da última auditoria',
        's-cov-note': 'pontos de ataque verificados', 's-last': 'Última auditoria', 's-last-note': '{profile}, {moment} · commits depois dela: {c}',
        's-never': 'Nenhuma auditoria completa ainda. Ela roda ao fechar uma fase.', 's-by-sev': 'Abertos por gravidade',
        's-open-list': 'Achados abertos', 's-class': 'Classe de ataque', 's-sev': 'Gravidade', 's-backlog': 'Pendência',
        's-found': 'Encontrado', 's-audits': 'Auditorias', 's-when': 'Quando', 's-profile': 'Profundidade', 's-scope': 'Alcance',
        's-cov-c': 'Cobertura', 's-conf-c': 'Confirmados', 's-nv-c': 'A confirmar', 's-rej-c': 'Descartados',
        's-report': 'Relatório', 's-open-report': 'Abrir o relatório',
        's-prs': 'Nos pull requests', 's-prs-text': 'Achados de segurança nos últimos 30 dias: {n}. Corrigidos antes do merge: {f}. A confirmar: {nv}.',
        's-prs-none': 'Nenhum achado de segurança em pull request nos últimos 30 dias.',
        's-none': 'Nada aberto.',
        's-note': 'Só aparecem a classe, o lugar e a gravidade: o relato completo de cada achado fica fora do repositório, para não expor uma falha antes de corrigida.',
        'sev-critical': 'Crítico', 'sev-high': 'Alto', 'sev-medium': 'Médio', 'sev-low': 'Baixo', 'sev-info': 'Informativo',
        'sev-nv': 'A confirmar', 'sev-word': {'critical': 'crítico', 'high': 'alto', 'medium': 'médio', 'low': 'baixo', 'info': 'informativo'},
        'p-quick': 'Rápida', 'p-standard': 'Padrão', 'p-deep': 'Profunda',
        'sc-full': 'Repositório inteiro', 'sc-changes': 'Mudanças desde a anterior', 'sc-paths': 'Caminhos escolhidos',
        'm-adoption': 'Adoção do kit', 'm-asked': 'A pedido', 'm-phase': 'Fecho de {p}',
        'a-complete': 'Completa', 'a-incomplete': 'Incompleta',
        'wd-title': 'Palavras deste painel', 'wd-count': ('{n} termo, sem jargão', '{n} termos, sem jargão'),
        'words': [
            ('Item', 'Uma coisa que o projeto entrega, uma linha do inventário. Só está pronto quando foi verificado e nada pede uma segunda olhada.'),
            ('Fase', 'Um trecho do plano, com seus itens e uma estimativa em dias. Uma fecha antes de a próxima abrir.'),
            ('Escopo', 'Tudo o que foi combinado construir. O que fica de fora também é anotado, com o motivo.'),
            ('Pendência (backlog)', 'O que um conjunto de tarefas deixou sem fazer, com o motivo e a fase em que volta.'),
            ('Decisão assumida', 'Uma escolha que o agente fez porque nada dizia o contrário. Vale até você confirmar ou trocar.'),
            ('Token', 'A unidade que o plano do agente conta: um pedaço de palavra que ele leu ou escreveu.'),
            ('Previsão', 'O dia provável em que o trabalho termina: hoje mais a parte do plano que falta. Não é um compromisso.'),
            ('Atalho deliberado', 'Uma solução mais simples que o agente escolheu de propósito, marcada no código com o momento de revisar.'),
        ],
        'word-api': ('Valor a preço de API', 'O que os mesmos tokens custariam pagos um a um, fora de um plano. Os planos Pro e Max não cobram esse valor.'),
        'sources': 'Fontes: <code>docs/goals.md</code>, <code>docs/inventory</code>, <code>docs/roadmap.md</code>, <code>docs/decisions.md</code>, <code>docs/backlog</code> e <code>docs/dashboard</code>. Gerado por <code>scripts/dashboard.py</code>.',
        'credits': 'As métricas de sessão, o reuso de código e a lista de atalhos deste painel adaptam o <a href="https://github.com/DietrichGebert/ponytail">ponytail</a>, de Dietrich Gebert (licença MIT).',
        'credits-review': 'A revisão de código e suas métricas adaptam o <a href="https://github.com/alibaba/open-code-review">open-code-review</a>, da Alibaba (licença Apache 2.0).',
        'credits-security': 'A auditoria de segurança adapta o <a href="https://github.com/cloudflare/security-audit-skill">security-audit</a>, da Cloudflare (licença MIT).',
        'credits-skills': 'A entrevista com o maker, o protótipo, o diagnóstico de bugs e o roteiro de configuração adaptam o <a href="https://github.com/mattpocock/skills">mattpocock/skills</a>, de Matt Pocock (licença MIT).',
        'credits-kit': 'Feito com o <a href="https://github.com/brahm/project-kit">Project Kit</a>, idealizado por <a href="https://github.com/brahm">Wagner Brahm</a>.',
        'months': ['janeiro', 'fevereiro', 'março', 'abril', 'maio', 'junho', 'julho', 'agosto',
                   'setembro', 'outubro', 'novembro', 'dezembro'],
        'long-date': '{d} de {month} de {y}', 'short-date': '{d} {mon}', 'decimal': ',', 'html-lang': 'pt-BR',
        'tok-m': ' mi', 'tok-k': ' mil', 'usd': 'US$ {v}',
    },
}


# ------------------------------------------------------------ the sources

def read_tsv(path):
    """The rows of a TSV file as dicts, without the `#` lines of its header."""
    with open(path, newline='', encoding='utf-8') as f:
        lines = [line for line in f if not line.startswith('#')]
    return list(csv.DictReader(lines, delimiter='\t', quoting=csv.QUOTE_NONE))


def write_tsv(path, columns, rows):
    """Rewrites a TSV file of docs/dashboard, keeping its `#` header lines."""
    head = [line for line in path.read_text(encoding='utf-8').splitlines(keepends=True)
            if line.startswith('#')] if path.exists() else []
    with open(path, 'w', newline='', encoding='utf-8') as f:
        f.writelines(head)
        w = csv.DictWriter(f, columns, delimiter='\t', quoting=csv.QUOTE_NONE, quotechar=None,
                           lineterminator='\n', extrasaction='ignore')
        w.writeheader()
        w.writerows(rows)


def tsv_columns(path):
    """The column names of a TSV file, or [] when it has none."""
    if not path.exists():
        return []
    with open(path, encoding='utf-8') as f:
        line = next((line for line in f if not line.startswith('#')), '')
    return line.rstrip('\n').split('\t') if line.strip() else []


# The files whose history in git is the history of the dashboard.
SOURCES = ('docs/inventory', 'docs/dashboard/phases.tsv', 'docs/roadmap.md', 'docs/backlog/deferred.tsv')


def git_out(*args):
    """The output of a git command at the root, or '' when git cannot answer."""
    try:
        done = subprocess.run(['git', '-C', str(ROOT), *args], capture_output=True, timeout=120)
    except (OSError, subprocess.SubprocessError):
        return b''
    return done.stdout if done.returncode == 0 else b''


def day_row(day, items, phases, backlog):
    """The counts of one day: the row of the history."""
    totals = collections.Counter(i['state'] for i in items)
    row = {'date': day.isoformat(), 'in_scope': sum(totals[k] for k in STATES), **{k: totals[k] for k in STATES},
           'backlog_open': sum(b['status'] == 'open' for b in backlog),
           'forecast': forecast(phases, day)['now']['likely'].isoformat()}
    return {k: str(v) for k, v in row.items()}


def materialise(sha, root, blobs):
    """Writes the sources as they were at commit sha under root."""
    for line in git_out('ls-tree', '-r', sha, '--', *SOURCES).split(b'\n'):
        if b'\t' not in line:
            continue
        meta, path = line.split(b'\t', 1)
        blob = meta.split()[2].decode()
        if blob not in blobs:
            blobs[blob] = git_out('cat-file', 'blob', blob)
        target = root / path.decode()
        target.parent.mkdir(parents=True, exist_ok=True)
        target.write_bytes(blobs[blob])


def state_at(sha, tracks, tmp, blobs):
    """(items, phases, backlog) at commit sha, or None when they do not load (a format of an older kit)."""
    root = pathlib.Path(tmp) / sha
    materialise(sha, root, blobs)
    try:
        items = load_items(tracks, root, missing_ok=True)
        return items, load_phases(items, root, quiet=True), read_tsv(root / 'docs' / 'backlog' / 'deferred.tsv')
    except (SystemExit, OSError, KeyError, ValueError, TypeError):
        return None


def start_scope(tracks):
    """The items in scope at the first commit of a started project, or None (no git, not started yet).

    A commit whose AGENTS.md still has the "not started" section holds the
    examples of the template, not the plan; start-project removes it.
    """
    shas = git_out('log', '--first-parent', '--reverse', '--format=%H', 'HEAD', '--', *SOURCES, 'AGENTS.md').split()
    blobs = {}
    with tempfile.TemporaryDirectory() as tmp:
        for sha in shas:
            if b'<!-- kit:not-started begin -->' in git_out('show', f'{sha.decode()}:AGENTS.md'):
                continue
            state = state_at(sha.decode(), tracks, tmp, blobs)
            if state:
                return sum(i['state'] in STATES for i in state[0])
    return None


def past(tracks, tz):
    """[(day, snapshot, row)] from the git history of the sources, oldest first.

    One entry per commit (first parent of HEAD) that changed the sources,
    read as the dashboard reads the working tree; the last of a day is the
    point of that day. A commit whose sources do not load (a format of an
    older kit) is left out. Nothing is stored, so pull requests open at the
    same time cannot disagree: the history is what the branch holds.
    """
    commits = []
    for line in git_out('log', '--first-parent', '--reverse', '--format=%H %ct', 'HEAD', '--', *SOURCES).split(b'\n'):
        if line.strip():
            sha, when = line.decode().split()
            commits.append((datetime.datetime.fromtimestamp(int(when), tz).date(), sha))
    blobs, out = {}, []
    with tempfile.TemporaryDirectory() as tmp:
        for day, sha in commits:
            state = state_at(sha, tracks, tmp, blobs)
            if state:
                out.append((day, snapshot_now(*state), day_row(day, *state)))
    return out


def to_num(value):
    """The number in a TSV cell; 0 for an empty, `-` or broken one."""
    try:
        v = float(value or 0)
    except (TypeError, ValueError):
        return 0.0
    return v if v == v and abs(v) != float('inf') else 0.0


def to_day(value):
    """The date in a TSV cell, or None when it holds none."""
    try:
        return datetime.date.fromisoformat((value or '')[:10])
    except ValueError:
        return None


def item_state(row):
    """The state of one inventory row: one of STATES, `out` or `na`.

    An item is `done` only when its status is Done and nothing asks for a
    second look (`review` is `-`); Done with a reason to review is
    `review`, which does not count as done.
    """
    scope = row['scope'].strip()
    if scope != 'In':
        return 'out' if scope.startswith('Out') else 'na'
    status = row['status'].strip()
    if status == 'Done':
        return 'done' if row['review'].strip() in ('', '-') else 'review'
    if status not in STATUS_TO_STATE:
        sys.exit(f'{row["id"]}: unknown status "{status}" for a row in scope')
    return STATUS_TO_STATE[status]


def load_items(tracks, root=ROOT, missing_ok=False):
    """Every row of the inventory files named in config.toml, with its track and state."""
    rows = []
    for track in tracks:
        path = root / 'docs' / 'inventory' / f'{track}.tsv'
        if not path.exists():
            if missing_ok:          # a track added later, in the history
                continue
            sys.exit(f'{path.relative_to(root)}: named in config.toml but missing')
        for row in read_tsv(path):
            rows.append(row | {'track': track, 'state': item_state(row)})
    ids = collections.Counter(r['id'] for r in rows)
    twice = sorted(i for i, n in ids.items() if n > 1)
    if twice:
        sys.exit(f'inventory ids used twice: {twice}')
    return rows


def to_days(text):
    """An estimate in days, whole or not (2, 2.5, 2,5); None when it is not a number."""
    if not re.fullmatch(r'\d+(?:[.,]\d+)?', text):
        return None
    days = float(text.replace(',', '.'))
    return int(days) if days.is_integer() else days


def load_phases(items, root=ROOT, quiet=False):
    """The phases of the roadmap table, joined with their status and rows.

    The roadmap gives the id, the name, what the phase delivers and the
    estimate; phases.tsv gives the status, the dates and the track; the
    inventory gives the rows.
    """
    status = {r['phase']: r for r in read_tsv(root / 'docs' / 'dashboard' / 'phases.tsv')}
    row_re = re.compile(r'^\| \*\*([\w.-]+)\*\* (.+?) \| (.+) \| (\d+|-) \| (.+?) \|$')
    phases = []
    for line in (root / 'docs' / 'roadmap.md').read_text(encoding='utf-8').splitlines():
        m = row_re.match(line.strip())
        if not m:
            continue
        pid, name, delivers, planned_rows, estimate = m.groups()
        st = status.get(pid)
        if st is None:
            sys.exit(f'docs/dashboard/phases.tsv has no row for phase {pid} of the roadmap')
        if st['status'] not in PHASE_STATUSES:
            sys.exit(f'phase {pid}: status must be one of {PHASE_STATUSES}')
        counts = collections.Counter(i['state'] for i in items if i['phase'] == pid)
        total = sum(counts[k] for k in STATES)
        if planned_rows != '-' and int(planned_rows) != total and not quiet:
            print(f'warning: the roadmap gives {planned_rows} rows to {pid}, the inventory has {total}',
                  file=sys.stderr)
        days = estimate.strip()
        phases.append({
            'id': pid, 'name': name, 'delivers': delivers,
            'days': to_days(days), 'estimate': days,
            'status': st['status'], 'started': st.get('started', '-'), 'ended': st.get('ended', '-'),
            'track': (st.get('track') or '-').strip() or '-', 'counts': counts, 'total': total,
        })
    if not phases:
        sys.exit('docs/roadmap.md: the table of phases was not found')
    unknown = set(status) - {p['id'] for p in phases}
    if unknown:
        sys.exit(f'docs/dashboard/phases.tsv names phases the roadmap does not have: {sorted(unknown)}')
    stray = sorted({i['phase'] for i in items} - {p['id'] for p in phases} - {'done', '-', ''})
    if stray:
        sys.exit(f'the inventory names phases the roadmap does not have: {stray}')
    return phases


def load_decisions():
    """The rows of the tables of docs/decisions.md: id, date, decision and status."""
    path = ROOT / 'docs' / 'decisions.md'
    if not path.exists():
        return []
    row_re = re.compile(r'^\| (D-\d{3,}) \| (.+?) \| (.+) \| (.+?) \|$')
    rows = []
    for line in path.read_text(encoding='utf-8').splitlines():
        m = row_re.match(line.strip())
        if m:
            rows.append(dict(zip(('id', 'date', 'decision', 'status'), m.groups())))
    return rows


def assumed_decisions():
    """The decisions an agent settled and the maker has not confirmed or replaced."""
    return [d for d in load_decisions() if 'assumed' in d['status'].lower()]


def load_goals():
    """What docs/goals.md says the project is, in the project's own words.

    The page is read by its shape, not by its headings, so that it can be
    in any language: `summary` is the first paragraph under the title,
    `target` the first paragraph of the first section, and `rules` the
    first numbered list of the page.
    """
    out = {'summary': '', 'target': '', 'rules': []}
    path = ROOT / 'docs' / 'goals.md'
    if not path.exists():
        return out
    section, rules_in, block, kind = 0, None, [], None

    def close():
        nonlocal kind, rules_in
        text = ' '.join(block)
        block.clear()
        if kind == 'rule':
            if rules_in in (None, section):
                rules_in = section
                out['rules'].append(text)
        elif text and not (text.startswith('*') and text.endswith('*')):   # not the note under the title
            key = {0: 'summary', 1: 'target'}.get(section)
            if key and not out[key]:
                out[key] = text
        kind = None

    for line in path.read_text(encoding='utf-8').splitlines() + ['']:
        s = line.strip()
        rule = re.match(r'\d+\.\s+(.*)', s)
        if s.startswith('#') or not s or rule:
            close()
            section += s.startswith('## ')
            if rule:
                kind = 'rule'
                block.append(rule.group(1))
        else:
            block.append(s)
    return out


def load_prs(repo, use_github):
    """The pull requests changed most recently, newest first, and where they came from."""
    if repo and use_github:
        try:
            out = subprocess.run(
                ['gh', 'api', '-X', 'GET', 'search/issues', '-f', f'q=repo:{repo} is:pr',
                 '-f', 'sort=updated', '-f', 'order=desc', '-f', 'per_page=10'],
                capture_output=True, text=True, timeout=60, check=True).stdout
            rows = []
            for it in json.loads(out)['items']:
                merged = (it.get('pull_request') or {}).get('merged_at')
                state = 'merged' if merged else it['state']
                rows.append({'number': it['number'], 'title': it['title'], 'state': state,
                             'date': (merged or it['updated_at'])[:10], 'url': it['html_url']})
            if rows:
                return rows, 'GitHub'
        except (OSError, subprocess.SubprocessError, ValueError, KeyError) as e:
            print(f'warning: GitHub did not answer ({e}); reading the merged pull requests of git', file=sys.stderr)
    # The first-parent history of the branch: a merge commit ("Merge pull
    # request #N from ...", its title in the body), or a squashed or rebased
    # pull request ("Title (#N)").
    try:
        out = subprocess.run(['git', '-C', str(ROOT), 'log', '--first-parent', '-n', '300',
                              '--format=%cs%x09%s%x09%b%x00'],
                             capture_output=True, text=True, check=True).stdout
    except (OSError, subprocess.SubprocessError):
        return [], 'git'
    rows, seen = [], set()
    for entry in out.split('\0'):
        date, _, rest = entry.strip().partition('\t')
        subject, _, body = rest.partition('\t')
        merge = re.match(r'Merge pull request #(\d+) ', subject)
        squash = re.fullmatch(r'(.+) \(#(\d+)\)', subject.strip())
        if merge:
            number = int(merge.group(1))
            title = body.strip().splitlines()[0] if body.strip() else subject
        elif squash:
            number, title = int(squash.group(2)), squash.group(1)
        else:
            continue
        if number in seen:
            continue
        seen.add(number)
        url = f'https://github.com/{repo}/pull/{number}' if repo else ''
        rows.append({'number': number, 'title': title, 'state': 'merged', 'date': date, 'url': url})
    return rows[:10], 'git'


def forecast(phases, today):
    """The forecast, worked out from the plan and the progress.

    forecast.tsv says how many days the whole work takes: least, likely and
    most. The share still to do is measured in the estimated days of the
    phases: a phase that ended counts whole, a phase in progress counts by
    the share of its rows that are done, the others count nothing. Today's
    forecast is today plus that share of the plan's days.
    """
    plan = {r['key']: r['value'] for r in read_tsv(HERE / 'forecast.tsv')}
    base = datetime.date.fromisoformat(plan['baseline_date'])
    days = {k: int(plan[f'days_{k}']) for k in ('low', 'likely', 'high')}
    total = sum(p['days'] for p in phases if p['days'])
    earned = 0.0
    for p in phases:
        if not p['days']:
            continue
        if p['status'] == 'done':
            earned += p['days']
        elif p['status'] in ('in-progress', 'paused') and p['total']:
            earned += p['days'] * p['counts']['done'] / p['total']
    left = 1 - earned / total if total else 1.0
    add = datetime.timedelta
    return {'base': base, 'left': left, 'days': days,
            'plan': {k: base + add(days=v) for k, v in days.items()},
            'now': {k: today + add(days=round(v * left)) for k, v in days.items()}}


def next_phases(phases):
    """The phases to work on next: the first not started of each track.

    Phases are taken in the order of the roadmap. Phases without a track
    (`-`) form one sequence of their own. A track only offers its next phase
    when every untracked phase before it is done, so a common base is
    finished before the tracks that depend on it start.
    """
    found, seen = [], set()
    for n, p in enumerate(phases):
        if p['status'] != 'not-started' or p['track'] in seen:
            continue
        before = [q for q in phases[:n] if q['track'] == '-' and q['status'] != 'done']
        if p['track'] != '-' and before:
            continue
        seen.add(p['track'])
        found.append(p)
    return found


def snapshot_now(items, phases, backlog):
    """The status of every item, phase and backlog row, keyed by kind and id."""
    snap = {('item', i['id']): i['state'] for i in items}
    snap.update({('phase', p['id']): p['status'] for p in phases})
    snap.update({('backlog', b['id']): b['status'] for b in backlog})
    return snap


def load_changes(days, snap, today):
    """Every change of status, dated by the day of the commit that made it.

    days is past(); the first of them is the starting point, with nothing
    counted as a change. What changed in the working tree since the last
    commit is dated today too.
    """
    changes = []
    points = [(d, s) for d, s, _ in days] + [(today, snap)]
    for (_, old), (day, new) in zip(points, points[1:]):
        for (kind, key), state in sorted(new.items()):
            before = old.get((kind, key), 'new')
            if before != state:
                changes.append({'date': day.isoformat(), 'kind': kind, 'id': key, 'from': before, 'to': state})
    return changes


def load_scope(in_scope, today, start=None):
    """The ledger of the scope: where it started, then each change with its price.

    These are the rows of docs/dashboard/scope.tsv: the first holds the
    items the scope started with, each later one the items it added (+) or
    cut (-). Each row gets `scope`, the items in scope after it, worked out
    here and never stored, so two branches that both changed the scope sum
    up right once merged. A file of kit 1.22.0 stored that total in a column
    `scope`; it is read as such. While the file has no rows, the ledger
    starts with the scope of the first commit of the sources (start, from
    start_scope()), so a change after it asks for its row.
    """
    path = HERE / 'scope.tsv'
    rows = read_tsv(path) if path.exists() else []
    # Two branches that both wrote the start keep both copies when they merge (merge=union), on
    # the same day or not: the start is a row whose items have no sign, and only the earliest counts.
    starts = [r for r in rows if re.fullmatch(r'\d+', (r.get('items') or '').strip())]
    first_row = min(starts, key=lambda r: r.get('date') or '', default=None)
    rows = sorted([r for r in rows if r is first_row or not any(s is r for s in starts)],
                  key=lambda r: (r.get('date') or '', r is not first_row))
    totals = 'items' not in tsv_columns(path)
    blank = dict.fromkeys(SCOPE_COLUMNS, '-')
    if not rows:
        totals = True
        first = start() if callable(start) else start      # asked only when the file has no rows
        rows = [blank | {'date': today.isoformat(), 'scope': str(in_scope if first is None else first)}]
    scope = 0
    for n, r in enumerate(rows):
        cell = (r.get('scope' if totals else 'items') or '').strip()
        if None in r.values() or not re.fullmatch(r'\d+' if totals or not n else r'[+-]?\d+', cell):
            sys.exit(f'docs/dashboard/scope.tsv: the row of {r.get("date")} needs its {len(SCOPE_COLUMNS)} columns, '
                     'the items as a number: where the scope started on the first row, then + or - the items each change adds or cuts')
        change = int(cell) - scope if totals else int(cell)
        r['items'] = f'{change:+d}' if n else str(change)
        scope += change
        r['scope'] = str(scope)
    return rows


def scope_lag(ledger, in_scope):
    """What to run when the scope changed and the ledger does not say why, or None."""
    last = int(ledger[-1]['scope'])
    if last == in_scope:
        return None
    return (f'the scope went from {last} to {in_scope} items and docs/dashboard/scope.tsv does not say why: run '
            '`python3 scripts/dashboard.py --scope "what changed and why" [--decision D-nnn] [--days N]`')


def add_scope(args, ledger, in_scope, done, today):
    """Adds to the ledger the change of scope the agent describes. Returns its row."""
    what = ' '.join(args.scope.split())
    if not what:
        sys.exit('--scope needs a sentence: what changed in the scope, and why')
    decision = args.decision or '-'
    known = {d['id']: d for d in load_decisions()}
    if decision != '-' and decision not in known:
        sys.exit(f'--decision {decision}: docs/decisions.md has no such decision')
    # Without a decision of the maker behind it, the change is the agent's.
    by = args.by or ('agent' if decision == '-' or 'assumed' in known[decision]['status'].lower() else 'maker')
    delta = in_scope - int(ledger[-1]['scope'])
    # The price in tokens is an estimate: what an item cost so far, times the items added or cut.
    import sessions
    spent = sum(to_num(r.get('tokens')) for r in sessions.read_rows(HERE / 'sessions.tsv'))
    row = {'date': today.isoformat(), 'decision': decision, 'items': f'{delta:+d}', 'scope': str(in_scope),
           'days': '-' if args.days is None else str(args.days),
           'tokens': str(round(delta * spent / done)) if done and spent else '-', 'by': by, 'what': what}
    write_tsv(HERE / 'scope.tsv', SCOPE_COLUMNS, ledger + [row])
    return row


def load_sessions(tz, today):
    """The rows of sessions.tsv up to today, oldest first, each with its start in the page's time zone."""
    import sessions
    rows = []
    for r in sessions.read_rows(HERE / 'sessions.tsv'):
        try:
            at = datetime.datetime.fromisoformat(r['started'].replace('Z', '+00:00')).astimezone(tz)
        except (KeyError, ValueError, AttributeError, TypeError):
            continue
        if at.date() <= today:
            rows.append({**r, 'at': at})
    return sorted(rows, key=lambda r: r['at'])


def cost_of(row):
    """What a session would cost at API prices, or None when it has no price."""
    try:
        value = float(row.get('cost_usd') or '-')
    except ValueError:
        return None
    return value if value == value and abs(value) != float('inf') else None


# ---------------------------------------------------------------- the page

def esc(text):
    return html.escape(str(text), quote=True)


def md(text):
    """Inline Markdown of a page of docs as HTML: bold kept, links and code as their text."""
    text = re.sub(r'\[([^\]]+)\]\([^)]*\)', r'\1', text)
    return re.sub(r'\*\*(.+?)\*\*', r'<b>\1</b>', esc(text.replace('`', '')))


class Page:
    """Formats numbers, dates and words in the language of config.toml."""

    def __init__(self, lang):
        if lang not in LABELS:
            sys.exit(f'config.toml: language must be one of {sorted(LABELS)}')
        self.t = LABELS[lang]
        self.year = None                # the year of the page: a date of another year shows its own

    def __getitem__(self, key):
        return self.t[key]

    def num(self, value, digits=1):
        return f'{value:.{digits}f}'.replace('.', self.t['decimal'])

    def pl(self, key, n, **kw):
        """A phrase with a count: the label holds its singular and its plural."""
        one, many = self.t[key]
        return (one if n == 1 else many).format(n=n, **kw)

    def day(self, d):
        return self.t['long-date'].format(d=d.day, month=self.t['months'][d.month - 1], y=d.year)

    def short(self, d, year=True):
        text = self.t['short-date'].format(d=d.day, mon=self.t['months'][d.month - 1][:3])
        return f'{text} {d.year}' if year and d.year != self.year else text

    def tokens(self, n):
        """A count of tokens in thousands or millions: 12.4k, 184M."""
        for size, unit in ((1e6, 'tok-m'), (1e3, 'tok-k')):
            if abs(n) >= size:
                return self.num(n / size, 0 if abs(n) >= 100 * size else 1) + self.t[unit]
        return str(round(n))

    def usd(self, value):
        return self.t['usd'].format(v=self.num(value, 2 if value < 100 else 0))

    def state(self, s):
        """The label of the status of a phase."""
        return self.t['phase-done'] if s == 'done' else self.t.get(s, s)


# The tone of each state of an item: the colour of its dot and of its words.
TONE = {'done': 'ok', 'review': 'warn', 'partial': 'info', 'started': 'info', 'missing': 'idle'}


def k(text, tone=''):
    """A caption: small capitals in the page's monospace."""
    return f'<span class="k{" c-" + tone if tone else ""}">{text}</span>'


def chip(text, tone='idle'):
    """A status with its dot: ok, info, warn, bad, or idle (a hollow dot)."""
    return f'<span class="st t-{tone}"><span class="dot"></span>{text}</span>'


def head(t, title, caption='', lede=''):
    """The heading of a block: its title over a rule, a caption at the right, a sentence under it."""
    return (f'<div class="hd"><h2 class="h2">{title}</h2>{k(caption) if caption else ""}</div>'
            + (f'<p class="lede">{lede}</p>' if lede else ''))


def say(t, phrase, label=''):
    """A sentence ready to paste in the conversation with the agent, and the button that copies it."""
    return (f'<div class="say"><span class="m">{esc(phrase)}</span><button type="button" class="btn alt" '
            f'data-copy="{esc(phrase)}" data-done="{t["copied"]}">{label or t["copy"]}</button></div>')


def tests_label(t, value):
    kind, _, n = (value or 'none').partition(' ')
    return t['t-' + kind].format(n=n).strip() if 't-' + kind in t.t else value


def item_rows(t, rows, limit=10):
    """Items as a list, each with the mark of its state and the decisions its note cites."""
    def row(i):
        tags = ''.join(f'<span class="tg">{esc(d)}</span>'
                       for d in dict.fromkeys(re.findall(r'D-\d{3,}', i['note'] + ' ' + i['scope'])))
        label = t['out'] if i['state'] == 'out' else t[i['state']]
        return (f'<li class="it"><span class="mk mk-{i["state"]}" title="{esc(label)}"></span>'
                f'<span class="nm">{esc(i["item"])}<span class="sr"> ({esc(label)})</span></span>{tags}</li>')
    out = '<ul>' + ''.join(row(i) for i in rows[:limit]) + '</ul>'
    if len(rows) > limit:
        out += (f'<details class="more"><summary>{t.pl("more-items", len(rows) - limit)}</summary><ul>'
                + ''.join(row(i) for i in rows[limit:]) + '</ul></details>')
    return out


def evidence_coverage():
    """What scripts/check-evidence.py counts: items done, with evidence, legacy, missing; None before it ran."""
    import runpy
    try:
        return runpy.run_path(str(ROOT / 'scripts' / 'check-evidence.py'))['coverage']()
    except Exception:       # an older project without the script, or a register it cannot read
        return None


def prepare(c):
    """Works out once what more than one block of the page shows."""
    t = c.t
    c.scope = [i for i in c.items if i['state'] in STATES]
    c.totals = collections.Counter(i['state'] for i in c.scope)
    c.n_scope, c.n_done = len(c.scope), c.totals['done']
    c.evidence = evidence_coverage()
    c.open_items = [b for b in c.backlog if b['status'] == 'open']
    c.current = [p for p in c.phases if p['status'] == 'in-progress']
    c.upcoming = next_phases(c.phases)
    c.slip = (c.fc['now']['likely'] - c.fc['plan']['likely']).days
    c.margin = max(0, (c.fc['plan']['high'] - c.fc['plan']['likely']).days)
    c.slip_text = (t['fc-same'] if c.slip == 0 else
                   t.pl('fc-later', c.slip) if c.slip > 0 else t.pl('fc-earlier', -c.slip))
    c.urgent = c.security['severity']['critical'] + c.security['severity']['high']
    c.tokens = sum(to_num(r.get('tokens')) for r in c.sessions)
    priced = [v for v in map(cost_of, c.sessions) if v is not None]
    c.cost = sum(priced) if priced and c.show_cost else None
    c.last_tests = next((r['tests'] for r in reversed(c.sessions) if (r.get('tests') or 'none') != 'none'), 'none')
    c.start = int(c.ledger[0]['scope'])
    c.lag = int(c.ledger[-1]['scope']) != c.n_scope
    c.doc = (lambda page: f'https://github.com/{esc(c.cfg["repo"])}/blob/HEAD/docs/{page}') if c.cfg.get('repo') else None

    # What only the maker can move: a merge held by the review, a severe
    # finding, and each decision the agent assumed.
    c.turn = []
    if c.review_open:
        c.turn.append({'kind': t['tn-fix'], 'tone': 'bad', 'title': t.pl('need-review', c.review_open),
                       'text': t['tn-fix-text'], 'phrase': t['tn-fix-say']})
    if c.urgent:
        c.turn.append({'kind': t['tn-sec'], 'tone': 'bad', 'title': t.pl('need-security', c.urgent),
                       'text': t['tn-sec-text'], 'phrase': t['tn-sec-say']})
    for d in c.assumed:
        first, dot, rest = d['decision'].partition('. ')
        title, text = (first.rstrip('.'), rest) if len(first) <= 110 else (d['id'], d['decision'])
        day = to_day(d['date'])
        c.turn.append({'kind': t['tn-confirm'].format(id=esc(d['id']), date=t.short(day) if day else esc(d['date'])),
                       'tone': 'info',
                       'title': md(title), 'text': md(text) if text else t['tn-confirm-text'],
                       'phrase': t['tn-confirm-say'].format(id=d['id'])})


# ---------------------------------------------------------- the view "Today"

def progress(c):
    """The phases side by side, one segment an item, coloured by its state."""
    t, cols = c.t, []
    for p in c.phases:
        counts, total = p['counts'], p['total']
        if 0 < total <= 30:
            segs = ''.join(f'<span class="sg sg-{s}"></span>' * counts[s] for s in STATES)
        elif total:
            segs = ''.join(f'<span class="sg sg-{s}" style="flex:{counts[s]}"></span>' for s in STATES if counts[s])
        else:                           # a phase without rows shows its own status
            state = {'done': 'done', 'in-progress': 'started', 'paused': 'started'}.get(p['status'], 'missing')
            segs = f'<span class="sg sg-{state}"></span>'
        here = p['status'] == 'in-progress'
        name = f'{esc(p["id"])} {esc(p["name"])}'
        cols.append(f'<div class="ph{" here" if here else ""}" style="flex:{max(1, min(total, 30))} 1 72px" '
                    f'title="{name}"><div class="sgs">{segs}</div>{k(name + (" · " + t["here"] if here else ""))}</div>')
    parts = [(t.pl('n-done', c.n_done), 'ok')]
    if c.totals['review']:
        parts.append((t.pl('n-review', c.totals['review']), 'warn'))
    parts += [(t.pl('n-doing', c.totals['started'] + c.totals['partial']), 'info'),
              (t.pl('n-todo', c.totals['missing']), 'idle')]
    return (f'<div class="prog"><div class="phs" role="img" aria-label="{esc(", ".join(p[0] for p in parts))}">'
            f'{"".join(cols)}</div><div class="lgd">{"".join(chip(text, tone) for text, tone in parts)}</div></div>')


def signs(c):
    """The four vital signs of the project: deadline, scope, cost and trust."""
    t, fc = c.t, c.fc

    def sign(label, status, big, text, href, link):
        return (f'<a class="sign" href="{href}"><span class="sign-h">{k(label)}{status}</span>'
                f'<span class="sign-n">{big}</span><span class="sign-t">{text}</span>'
                f'<span class="sign-l">{link}</span></a>')

    if c.slip <= 0:
        status = chip(t['sg-ontime'] if c.slip == 0 else t['sg-ahead'], 'ok')
    elif c.slip <= c.margin:
        status = chip(t['sg-margin'], 'info')
    else:
        status = chip(t['sg-attention'], 'warn')
    text = (c.slip_text[:1].upper() + c.slip_text[1:] + '. '
            + t['sg-range'].format(low=t.short(fc['now']['low']), high=t.short(fc['now']['high'])))
    out = [sign(t['sg-deadline'], status, t.short(fc['now']['likely']), text, '#dk-chart', t['sg-deadline-l'])]

    changes = len(c.ledger) - 1
    growth = (c.n_scope - c.start) / c.start if c.start else 0
    if c.lag:
        status = chip(t['sg-lag'], 'warn')
    elif growth > .2:
        status = chip(t['sg-grew'].format(p=round(100 * growth)), 'warn')
    else:
        status = chip(t['sg-steady'], 'ok')
    began = to_day(c.ledger[0]['date'])
    text = (t.pl('sg-scope-changed', changes, start=c.start) if changes else
            t['sg-scope-same'].format(date=t.short(began) if began else '–'))
    out.append(sign(t['sg-scope'], status, t.pl('n-items', c.n_scope), text, '#dk-ledger', t['sg-scope-l']))

    if c.sessions:
        text = ' '.join(x for x in (
            t['sg-cost-api'].format(v=t.usd(c.cost)) if c.cost is not None else '',
            t['sg-cost-per'].format(v=t.tokens(c.tokens / c.n_done)) if c.n_done else t['sg-cost-early']) if x)
        out.append(sign(t['sg-cost'], chip(t.pl('n-sessions', len(c.sessions))), t.tokens(c.tokens) + ' tokens',
                        text, '#dk-tokens', t['sg-cost-l']))
    else:
        out.append(sign(t['sg-cost'], chip(t.pl('n-sessions', 0)), '–', t['sg-cost-none'], '#dk-tokens', t['sg-cost-l']))

    ready, kind = c.n_done + c.totals['review'], c.last_tests.split(' ')[0]
    if c.review_open or c.urgent or kind == 'fail':
        status = chip(t['sg-attention'], 'warn')
    elif c.totals['review']:
        status = chip(t['sg-toreview'], 'info')
    else:
        status = chip(t['sg-good'], 'ok')
    text = t['sg-trust-text'] + ' ' + (t['sg-tests'].format(v=esc(tests_label(t, c.last_tests)))
                                       if kind != 'none' else t['sg-tests-none'])
    out.append(sign(t['sg-trust'], status, t['of'].format(a=c.n_done, b=ready) if ready else '–', text,
                    '#dk-trust', t['sg-trust-l']))
    return '<div class="signs">' + ''.join(out) + '</div>'


def since_band(c):
    """What happened in the last seven days. The page's script narrows it
    to the days since the reader's last visit, which their browser keeps."""
    t = c.t
    days = collections.defaultdict(lambda: [0, 0, 0, 0])    # items done, changes of scope, sessions, tokens
    for ch in c.changes:
        if ch['kind'] == 'item' and ch['to'] == 'done':
            days[ch['date']][0] += 1
    for r in c.ledger[1:]:
        days[r['date']][1] += 1
    for s in c.sessions:
        day = days[s['at'].date().isoformat()]
        day[2] += 1
        day[3] += round(to_num(s.get('tokens')))
    first = (c.today - datetime.timedelta(days=6)).isoformat()
    week = [sum(v[n] for d, v in days.items() if d >= first) for n in range(4)]
    week[3] = t.tokens(week[3])
    cells = ' · '.join(f'{t[key]}: <b data-s="{n}">{week[n]}</b>'
                       for n, key in enumerate(('sn-done', 'sn-scope', 'sn-sessions', 'sn-tokens')))
    return (f'<div class="since"><div class="wrap since-in" id="dk-since" data-days="{esc(json.dumps(days))}" '
            f'data-label="{t["sn-visit"]}" data-m="{t["tok-m"]}" data-k="{t["tok-k"]}" data-dec="{t["decimal"]}">'
            f'<span class="k" id="dk-since-k">{t["sn-week"]}</span><p>{cells}</p></div></div>')


def now_block(c):
    """Now: the item in progress and where it stands, the one finished before it, the one that follows."""
    t, o = c.t, []
    w = o.append
    phase_of = {p['id']: p for p in c.phases}
    ids = [p['id'] for p in c.current]
    in_scope = {i['id']: i for i in c.scope}
    last = c.sessions[-1] if c.sessions else None
    w('<section class="blk wrap" id="dk-now">' + head(
        t, t['nw-title'], t['nw-session'].format(date=t.short(last['at'].date()), time=f'{last["at"]:%H:%M}')
        if last else t['nw-no-session'], t['nw-lede']) + '<div class="now">')

    done = [ch for ch in c.changes if ch['kind'] == 'item' and ch['to'] == 'done' and ch['id'] in in_scope]
    if done:
        ch = max(done, key=lambda ch: ch['date'])
        i, d = in_scope[ch['id']], to_day(ch['date'])
        w(f'<div class="side-col">{k(t["nw-done"] + (" · " + t.short(d) if d else ""), "ok")}<h3>{esc(i["item"])}</h3>'
          + chip(esc(t[i['state']]) + (': ' + esc(i['review']) if i['state'] == 'review' else ''), TONE[i['state']])
          + f'<span class="m small mut">{esc(i["id"])} · {esc(i["phase"])}</span></div>')
    else:
        w(f'<div class="side-col">{k(t["nw-done"])}<p class="mut">{t["nw-done-none"]}</p></div>')

    since = {ch['id']: ch['date'] for ch in c.changes if ch['kind'] == 'item' and ch['to'] in ('started', 'partial')}
    doing = [i for i in c.scope if i['state'] in ('started', 'partial')]
    doing = [i for i in doing if i['phase'] in ids] or doing
    doing.sort(key=lambda i: since.get(i['id'], ''), reverse=True)      # the one that moved last comes first
    w('<div class="panel focus">')
    if doing:
        i = doing[0]
        p = phase_of.get(i['phase'])
        peers = [x['id'] for x in c.scope if x['phase'] == i['phase']]
        d = to_day(since.get(i['id'])) or (to_day(p['started']) if p else None)
        w('<div class="focus-h">' + (chip(t.pl('nw-waiting', len(c.turn)), 'warn') if c.turn else chip(t['nw-clear'], 'info'))
          + k(t['nw-of'].format(a=peers.index(i['id']) + 1, b=len(peers))) + '</div>')
        w('<div>' + k(t['in-progress'] + (' ' + t['nw-since'].format(date=t.short(d)) if d else '')
                      + (f' · {esc(p["id"])} {esc(p["name"])}' if p else ''), 'info')
          + f'<h3 class="h3b">{esc(i["item"])}</h3>'
          + (f'<p class="mut">{esc(i["note"])}</p>' if i['note'].strip() not in ('', '-') else '') + '</div>')
        partial = i['state'] == 'partial'
        w(f'<div>{k(t["nw-where"])}<ol class="steps">'
          f'<li>{chip(t["nw-s1"] + " " + (t["nw-s-past"] if partial else t["nw-s-here"]), "ok" if partial else "info")}</li>'
          f'<li>{chip(t["nw-s2"] + (" " + t["nw-s-here"] if partial else ""), "info" if partial else "idle")}</li>'
          f'<li>{chip(t["nw-s3"], "idle")}</li></ol></div>')
        facts = [(t['nw-phase'], t['of'].format(a=p['counts']['done'], b=p['total']) if p else '–')]
        if last:
            facts += [(t['nw-last'], f'{t.short(last["at"].date())} {last["at"]:%H:%M}'),
                      (t['nw-last-tokens'], t.tokens(to_num(last.get('tokens')))),
                      (t['w-tests-c'], esc(tests_label(t, last.get('tests'))))]
        w('<div class="facts">' + ''.join(f'<div>{k(a)}<b>{b}</b></div>' for a, b in facts) + '</div>')
        if doing[1:]:
            w(f'<p class="mut small">{t["nw-also"]} ' + '; '.join(esc(x['item']) for x in doing[1:4])
              + (f' {t.pl("and-more", len(doing) - 4)}' if len(doing) > 4 else '') + '.</p>')
    else:
        w(f'<div>{k(t["in-progress"])}<h3 class="h3b">{t["nw-idle"]}</h3><p class="mut">'
          + (t['nw-idle-phase'].format(phase=esc(', '.join(f'{p["id"]} {p["name"]}' for p in c.current)))
             if c.current else t['no-current']) + '</p></div>')
    w('</div>')

    todo = [i for i in c.scope if i['state'] == 'missing' and i['phase'] in ids]
    back = [b for b in c.open_items if b['to_phase'] in ids]
    ahead = [i for p in c.upcoming[:1] for i in c.scope if i['phase'] == p['id'] and i['state'] == 'missing']
    if todo:
        nxt = (todo[0]['item'], chip(t['nw-queue'], 'idle'), f'{todo[0]["id"]} · {todo[0]["phase"]}')
    elif back:
        nxt = (back[0]['item'], chip(t['nw-back'], 'warn'), f'{back[0]["id"]} · {back[0]["to_phase"]}')
    elif c.current and not doing:
        nxt = (t['nw-close'].format(phase=f'{c.current[0]["id"]} {c.current[0]["name"]}'), chip(t['nw-close-n'], 'idle'), '')
    elif c.upcoming:
        p = c.upcoming[0]
        nxt = (ahead[0]['item'] if ahead else f'{p["id"]} {p["name"]}', chip(t['nw-next-phase'], 'idle'),
               f'{p["id"]} {p["name"]}')
    else:
        nxt = None
    w(f'<div class="side-col">{k(t["nw-next"])}')
    if nxt:
        w(f'<h3>{esc(nxt[0])}</h3>{nxt[1]}' + (f'<span class="m small mut">{esc(nxt[2])}</span>' if nxt[2] else ''))
    else:
        w(f'<p class="mut">{t["nothing-next"]}</p>')
    w('</div></div></section>')
    return '\n'.join(o)


def turn_block(c):
    """Your turn: what only the maker can move, each with a sentence to paste to the agent."""
    t = c.t
    o = ['<section class="blk wrap" id="dk-turn">'
         + head(t, t['tn-title'], t.pl('tn-count', len(c.turn)), t['tn-lede'] if c.turn else '')]
    if not c.turn:
        o.append(f'<p class="empty">{t["need-none"]}</p>')
    else:
        o.append('<div class="turns">' + ''.join(
            f'<article class="turn">{k(x["kind"], x["tone"])}<h3>{x["title"]}</h3><p class="mut">{x["text"]}</p>'
            + say(t, x['phrase']) + '</article>' for x in c.turn) + '</div>')
    o.append('</section>')
    return '\n'.join(o)


def work_block(c):
    """The work, as time runs: what is done, what is in progress, what follows."""
    t, o = c.t, []
    w = o.append
    doing_n = c.totals['started'] + c.totals['partial'] + c.totals['review']
    w('<section class="blk wrap" id="dk-work">' + head(
        t, t['wk-title'], ' · '.join((t.pl('n-done', c.n_done), t.pl('n-doing', doing_n), t.pl('n-todo', c.totals['missing']))),
        t['wk-lede']) + '<div class="cols3">')

    # Done: the items by the day they became done, then the phases that ended.
    in_scope = {i['id']: i for i in c.scope}
    when = {ch['id']: ch['date'] for ch in c.changes if ch['kind'] == 'item' and ch['to'] == 'done'}
    done = [(when.get(i['id'], ''), esc(i['item']),
             chip(esc(t[i['state']]) + (': ' + esc(i['review']) if i['state'] == 'review' else ''), TONE[i['state']]))
            for i in c.scope if i['state'] in ('done', 'review')]
    done += [(p['ended'] if to_day(p['ended']) else '', t['wk-phase-done'].format(phase=f'{esc(p["id"])} {esc(p["name"])}'),
              chip(t.pl('n-items', p['total']), 'ok')) for p in c.phases if p['status'] == 'done']
    done.sort(key=lambda x: x[0], reverse=True)
    w(f'<div class="wcol"><div class="wcol-h"><h3>{t["wk-done"]}</h3>{k(t["wk-done-k"])}</div>')
    if done:
        w('<ol>' + ''.join(
            f'<li class="li"><span class="li-t">{name}<span class="li-d">{t.short(to_day(d)) if to_day(d) else ""}</span></span>'
            f'{status}</li>' for d, name, status in done[:6]) + '</ol>')
        w(f'<a class="jump" href="#dk-map">{t["wk-see-map"]}</a>')
    else:
        w(f'<p class="empty">{t["nw-done-none"]}</p>')
    if c.prs:
        w(f'<div class="wcol-h sub-h"><h3>{t["prs"]}</h3>{k(t["prs-from"].format(source=c.prs_source))}</div><ul>')
        for pr in c.prs[:5]:
            link = f'<a href="{esc(pr["url"])}">#{pr["number"]}</a>' if pr['url'] else f'#{pr["number"]}'
            w(f'<li class="li"><span class="li-t"><span>{link} {esc(pr["title"])}</span>'
              f'<span class="li-d">{esc(pr["state"])} · {esc(pr["date"])}</span></span></li>')
        w('</ul>')
    w('</div>')

    # In progress: each phase under way, with the items it has open.
    w('<div class="wcol wide">')
    for p in c.current:
        rows = [i for i in c.scope if i['phase'] == p['id'] and i['state'] in ('started', 'partial', 'review')]
        back = [b for b in c.open_items if b['to_phase'] in (p['id'], 'end-of-phase')]
        d = to_day(p['started'])
        w(f'<div class="panel">{k(t["in-progress"] + (" " + t["nw-since"].format(date=t.short(d)) if d else ""), "info")}'
          f'<h3 class="h3b">{esc(p["id"])} {esc(p["name"])}</h3><p class="mut">{esc(p["delivers"])}</p>')
        w(item_rows(t, rows, 8) if rows else f'<p class="mut small">{t["wk-none-open"]}</p>')
        w('<div class="facts">' + ''.join(f'<div>{k(a)}<b>{b}</b></div>' for a, b in (
            (t['wk-items'], t['of'].format(a=p['counts']['done'], b=p['total'])),
            (t['wk-estimate'], t.pl('n-days', p['days']) if p['days'] else '–'),
            (t['wk-back'], len(back)))) + '</div></div>')
    if not c.current:
        w(f'<div class="panel">{k(t["in-progress"])}<h3 class="h3b">{t["no-current"]}</h3>'
          + (f'<p class="mut">{t["wk-next-is"].format(phase=esc(c.upcoming[0]["id"] + " " + c.upcoming[0]["name"]))}</p>'
             if c.upcoming else f'<p class="mut">{t["nothing-next"]}</p>') + '</div>')
    w('</div>')

    # Next: the items left in the phases under way, the backlog that comes back, then the next phases.
    ids = [p['id'] for p in c.current]
    queue = [(esc(i['item']), esc(i['phase']), chip(t['nw-queue'], 'idle'))
             for i in c.scope if i['state'] == 'missing' and i['phase'] in ids]
    queue += [(esc(b['item']), esc(b['id']), chip(t['nw-back'], 'warn')) for b in c.open_items if b['to_phase'] in ids]
    queue += [(f'{esc(p["id"])} {esc(p["name"])}', t.pl('n-days', p['days']) if p['days'] else '',
               chip(t.pl('n-items', p['total']), 'idle')) for p in c.upcoming]
    w(f'<div class="wcol"><div class="wcol-h"><h3>{t["wk-next"]}</h3>{k(t["wk-next-k"])}</div>')
    if queue:
        w('<ol>' + ''.join(f'<li class="li"><span class="li-t">{name}<span class="li-d">{side}</span></span>{status}</li>'
                           for name, side, status in queue[:7]) + '</ol>')
        if len(queue) > 7:
            w(f'<p class="mut small pad-t">{t.pl("wk-more", len(queue) - 7)}</p>')
    else:
        w(f'<p class="empty">{t["nothing-next"]}</p>')
    w('</div></div></section>')
    return '\n'.join(o)


def view_today(c):
    t = c.t
    cur = c.current[0] if c.current else None
    where = (t['hero-phase'].format(n=c.phases.index(cur) + 1, total=len(c.phases), name=esc(cur['name']))
             if cur else t['no-current'])
    finished = c.n_scope and c.n_done == c.n_scope and all(p['status'] == 'done' for p in c.phases)
    late = c.slip > c.margin
    if finished:
        line = t['h-done'] + ' ' + t.pl('h-all', c.n_scope)
    else:
        tone = ('h-attention' if c.review_open or c.urgent or late else
                'h-starting' if not c.n_done and not any(p['status'] == 'done' for p in c.phases) else 'h-well')
        line = (t[tone] + ' ' + t.pl('h-count', c.n_scope, done=c.n_done)
                + t['h-forecast'].format(date=t.day(c.fc['now']['likely']), slip=c.slip_text))
    side = (f'<p>{t.pl("hero-need", len(c.turn))}</p><a class="cta" href="#dk-turn">{t["hero-cta"]}</a>'
            if c.turn else f'<p>{t["hero-free"]}</p>')
    stamp = t['stamp'].format(date=t.day(c.today), commit=f'<span class="lc">{esc(c.commit)}</span>')
    return (f'<section class="view" id="dk-today"><div class="hero"><div class="wrap hero-in"><div class="hero-top">'
            f'<div class="hero-main">{k(where + " · " + stamp)}<h1>{line}</h1></div><div class="hero-side">{side}</div></div>'
            + progress(c) + signs(c) + '</div></div>' + since_band(c) + now_block(c) + turn_block(c) + work_block(c)
            + '</section>')


# ------------------------------------------------ the view "Scope and decisions"

def deal_block(c):
    """What was agreed, in the words of docs/goals.md, and what stays out."""
    t, g, o = c.t, c.goals, []
    w = o.append
    out = [i for i in c.items if i['state'] == 'out']
    na = sum(i['state'] == 'na' for i in c.items)
    w('<section class="blk wrap" id="dk-deal">' + head(t, t['dl-title'], t['dl-k']) + '<div class="deal"><div class="deal-main">')
    w(f'<div>{k(t["dl-sentence"])}<p class="lead">{md(g["summary"]) if g["summary"] else esc(c.cfg["target"])}</p></div>')
    if g['target']:
        w(f'<div>{k(t["dl-target"])}<p>{md(g["target"])}</p></div>')
    if g['rules']:
        w(f'<div>{k(t["dl-rules"])}<ol class="rules">' + ''.join(
            f'<li><span class="m">{n}</span><span>{md(rule)}</span></li>' for n, rule in enumerate(g['rules'][:8], 1)) + '</ol></div>')
    if len(c.cfg['tracks']) > 1:
        w(f'<div>{k(t["tracks"])}')
        for key, name in c.cfg['tracks'].items():
            counts = collections.Counter(i['state'] for i in c.scope if i['track'] == key)
            total = sum(counts.values())
            w(f'<div class="track"><div class="track-h"><span>{esc(name)}</span><b>{t["of"].format(a=counts["done"], b=total)}</b></div>'
              '<div class="sgs">' + ''.join(f'<span class="sg sg-{s}" style="flex:{counts[s]}"></span>' for s in STATES if counts[s])
              + '</div></div>')
        w('</div>')
    if c.doc:
        w(f'<a class="jump" href="{c.doc("goals.md")}">{t["dl-read"]}</a>')
    w(f'</div><div class="panel">{k(t["dl-out"], "bad")}')
    if out:
        w('<ul>' + ''.join(
            f'<li class="it"><span class="mk mk-out"></span><span class="nm">{esc(i["item"])}'
            f'<span class="why">{esc(i["scope"].partition(":")[2].strip())}</span></span></li>' for i in out[:12]) + '</ul>')
        if len(out) > 12:
            w(f'<p class="mut small">{t.pl("and-more", len(out) - 12)}</p>')
    else:
        w(f'<p class="mut">{t["dl-out-none"]}</p>')
    w(f'<p class="mut small">{t["dl-out-note"]}' + (' ' + t.pl('dl-na', na) if na else '') + '</p></div></div></section>')
    return '\n'.join(o)


def map_block(c):
    """The map of the scope: every item in scope under its phase, by its state."""
    t, o = c.t, []
    w = o.append
    out = sum(i['state'] == 'out' for i in c.items)
    counts = [t.pl('n-done', c.n_done), t.pl('n-doing', c.totals['started'] + c.totals['partial'] + c.totals['review']),
              t.pl('n-todo', c.totals['missing'])] + ([t.pl('n-out', out)] if out else [])
    w('<section class="blk wrap" id="dk-map">' + head(t, t['mp-title'], ' · '.join(counts)))
    w('<div class="lgd">' + ''.join(f'<span class="st"><span class="mk mk-{s}"></span>{esc(t[s])}</span>' for s in STATES)
      + f'<span class="st"><span class="tg">D-001</span>{t["mp-tag"]}</span></div><div class="map">')
    known = {p['id'] for p in c.phases}
    groups = [(p, [i for i in c.scope if i['phase'] == p['id']]) for p in c.phases]
    loose = [i for i in c.scope if i['phase'] not in known]
    for p, rows in groups:
        days = [t.short(d) for d in (to_day(p['started']), to_day(p['ended'])) if d]
        dates = t['range'].format(a=days[0], b=days[1]) if len(days) == 2 else ''.join(days)
        line = ' · '.join(x for x in (dates, t['of'].format(a=p['counts']['done'], b=p['total']) if p['total'] else '',
                                      t.pl('n-days', p['days']) if p['days'] else '') if x)
        tone = {'done': 'ok', 'in-progress': 'info'}.get(p['status'], '')
        w(f'<div class="mp"><div class="mp-h">{k(esc(p["id"]) + " · " + esc(t.state(p["status"])), tone)}'
          f'<h3>{esc(p["name"])}</h3><span class="m small mut">{line}</span></div>'
          f'<p class="mut small">{esc(p["delivers"])}</p>' + (item_rows(t, rows) if rows else '') + '</div>')
    if loose:
        w(f'<div class="mp"><div class="mp-h">{k(t["mp-loose"])}<h3>{t["mp-loose-h"]}</h3></div>{item_rows(t, loose)}</div>')
    w('</div></section>')
    return '\n'.join(o)


def burnup(c):
    """Scope and work done over time, the forecast ahead, and a mark at each change of the scope."""
    t, fc = c.t, c.fc
    pts = [(to_day(h['date']), round(to_num(h.get('in_scope'))), round(to_num(h.get('done'))))
           for h in c.history if to_day(h.get('date'))]
    marks = [(to_day(r['date']), int(r['scope']), r['decision'] if r['decision'] != '-' else str(n))
             for n, r in enumerate(c.ledger[1:], 1) if to_day(r['date'])]
    left = c.n_scope - c.n_done
    x0 = min([pts[0][0]] + [m[0] for m in marks])
    ends = [c.today, fc['plan']['likely']] + ([fc['now']['high']] if left else [])
    span = round(max(14, (max(ends) - x0).days) * 1.16) + 1          # room at the right for the last labels
    top = max([p[1] for p in pts] + [m[1] for m in marks] + [c.n_scope, 1])
    step = next((s for s in (1, 2, 3, 4, 5, 6, 8, 10, 15, 20, 25, 30, 40, 50, 75, 100, 150, 200, 250, 500, 1000, 2500, 5000)
                 if s * 4 >= top), math.ceil(top / 4))
    X = lambda d: 48 + max(0, (d - x0).days) / span * 692
    Y = lambda v: 254 - v / (step * 4) * 208
    o = ['<g class="g-grid">' + ''.join(f'<line x1="48" x2="740" y1="{Y(step * n):.1f}" y2="{Y(step * n):.1f}"/>'
                                         for n in range(5)) + '</g>']
    o += [f'<text class="ax" x="38" y="{Y(step * n) + 4:.1f}" text-anchor="end">{step * n}</text>' for n in range(5)]
    if span >= 75:                      # a tick a month, or a tick every few days
        ticks, d = [], (x0.replace(day=1) + datetime.timedelta(days=32)).replace(day=1)
        while (d - x0).days < span:
            ticks.append((d, t['months'][d.month - 1][:3]))
            d = (d + datetime.timedelta(days=32)).replace(day=1)
        ticks = ticks[::math.ceil(len(ticks) / 12)]
    else:
        ticks = [(d, t.short(d, year=False)) for d in (x0 + datetime.timedelta(days=round(n * span / 5)) for n in range(5))]
    o += [f'<text class="ax" x="{X(d):.1f}" y="278" text-anchor="{"start" if d == x0 else "middle"}">{esc(label)}</text>'
          for d, label in ticks]

    def steps(n):
        path = f'M{X(pts[0][0]):.1f},{Y(pts[0][n]):.1f}'
        for p in pts[1:]:
            path += f' H{X(p[0]):.1f} V{Y(p[n]):.1f}'
        return path
    xt, ys, yd = X(c.today), Y(c.n_scope), Y(c.n_done)
    o.append(f'<path class="g-done" d="{steps(2)} V254 H{X(pts[0][0]):.1f} Z"/><path class="g-done-l" d="{steps(2)}"/>')

    def label(x, y, text, cls, anchor):
        """A label beside a line, turned to the other side when it would leave the chart."""
        room = 7 * len(text)
        if anchor == 'end' and x - room < 4:
            anchor, x = 'start', x + 12
        elif anchor == 'start' and x + room > 796:
            anchor, x = 'end', x - 12
        return f'<text class="{cls}" x="{x:.1f}" y="{y}" text-anchor="{anchor}">{esc(text)}</text>'

    xp = X(fc['plan']['likely'])
    plan = t['g-plan'].format(date=t.short(fc['plan']['likely'], year=False))
    if left:
        xl, xk, xh = (X(fc['now'][key]) for key in ('low', 'likely', 'high'))
        o.append(f'<path class="g-cone" d="M{xt:.1f},{yd:.1f} L{xl:.1f},{ys:.1f} L{xh:.1f},{ys:.1f} Z"/>'
                 f'<path class="g-fc" d="M{xt:.1f},{yd:.1f} L{xk:.1f},{ys:.1f}"/>'
                 f'<path class="g-ahead" d="M{xt:.1f},{ys:.1f} H740"/>')
        now = t['g-forecast'].format(date=t.short(fc['now']['likely'], year=False))
        if abs(xk - xp) < 4:
            o.append(label(xk, 30, t['g-both'].format(date=t.short(fc['plan']['likely'], year=False)), 'axb c-info', 'middle'))
        else:
            o.append(label(xp + (6 if xp > xk else -6), 30, plan, 'ax', 'start' if xp > xk else 'end'))
            o.append(label(xk + (8 if xk > xp else -8), 30, now, 'axb c-info', 'start' if xk > xp else 'end'))
        o.append(f'<circle class="g-end" cx="{xk:.1f}" cy="{ys:.1f}" r="5"/>')
        if yd - ys > 30 and xt < 640:
            o.append(f'<path class="g-gap" d="M{xt + 10:.1f},{ys + 6:.1f} h8 m-4,0 V{yd - 6:.1f} m-4,0 h8"/>'
                     + label(xt + 24, round((ys + yd) / 2) + 4, t.pl('g-left', left), 'axb', 'start'))
    else:
        o.append(label(xp - 6, 30, plan, 'ax', 'end'))
    o.append(f'<path class="g-scope" d="{steps(1)}"/><line class="g-today" x1="{xt:.1f}" x2="{xt:.1f}" y1="22" y2="254"/>'
             f'<line class="g-planl" x1="{xp:.1f}" x2="{xp:.1f}" y1="36" y2="254"/>'
             + label(xt, 15, t['g-today'], 'axb', 'middle'))
    last_x, above = None, False
    for n, (d, scope, name) in enumerate(marks):
        x, y = X(d), Y(scope)
        o.append(f'<circle class="g-mark" cx="{x:.1f}" cy="{y:.1f}" r="4"/>')
        if len(marks) - n <= 10:        # the last ten carry their number: more would run into one another
            # A mark close to the one before it carries its number on the other side of the line.
            above = y > 34 and not (above and last_x is not None and x - last_x < 7 * len(name) + 8)
            last_x = x
            o.append(f'<text class="axb" x="{x:.1f}" y="{y - 10 if above else y + 18:.1f}" text-anchor="middle">{esc(name)}</text>')
    aria = t.pl('g-aria', len(marks), start=c.start, scope=c.n_scope, done=c.n_done, left=left,
                date=t.day(fc['now']['likely']))
    return (f'<svg viewBox="0 0 800 290" role="img" aria-label="{esc(aria)}" class="burn">' + ''.join(o) + '</svg>')


def ledger_block(c):
    """The decisions that changed the scope, as a statement: each with its price, and the balance."""
    t, fc, o = c.t, c.fc, []
    w = o.append
    rows, d = c.ledger, t.day
    changes = len(rows) - 1

    def signed(n, text):
        return ('+' if n > 0 else '−' if n < 0 else '') + text

    def price(cell, fmt):
        """A signed cell of the ledger and its number; a dash for one that was not estimated."""
        try:
            n = int(cell)
        except (TypeError, ValueError):
            return '<td class="n mut">–</td>', 0
        return f'<td class="n{" c-ok" if n < 0 else ""}">{signed(n, fmt(abs(n)))}</td>', n

    w('<section class="blk wrap" id="dk-ledger">' + head(
        t, t['lg-title'], t.pl('lg-count', changes) + ' · ' + t['lg-balance'].format(n=signed(c.n_scope - c.start, str(abs(c.n_scope - c.start)))),
        t['lg-lede']))
    w(f'<div class="chart-row"><div class="panel" id="dk-chart"><div class="chart-h">{k(t["g-title"])}<div class="lgd">'
      f'<span class="st"><span class="key-line"></span>{t["g-scope"]}</span>'
      f'<span class="st"><span class="key-area"></span>{t["g-done"]}</span>'
      f'<span class="st"><span class="key-dash"></span>{t["g-fc"]}</span></div></div>'
      f'<div class="scroll">{burnup(c)}</div></div>'
      f'<div class="read">{k(t["g-read"])}<p>{t["g-read-1"]}</p><p>{t["g-read-2"]}</p><p>{t["g-read-3"]}</p>'
      f'<div class="rule-t">{k(t["forecast"])}'
      f'<p>{t["fc-plan"].format(date=d(fc["base"]), low=d(fc["plan"]["low"]), high=d(fc["plan"]["high"]), likely=d(fc["plan"]["likely"]))}</p>'
      f'<p>{t["fc-now"].format(low=d(fc["now"]["low"]), high=d(fc["now"]["high"]), likely=d(fc["now"]["likely"]), left=t.num(100 * fc["left"]))}</p>'
      f'<p class="mut small">{t["fc-note"]}</p></div></div></div>')

    w(f'<div class="scroll"><table class="lg"><thead><tr><th>{t["lg-n"]}</th><th>{t["date"]}</th><th>{t["lg-what"]}</th>'
      f'<th>{t["lg-by"]}</th><th class="n">{t["lg-items"]}</th><th class="n">{t["lg-days"]}</th>'
      f'<th class="n">{t["lg-tokens"]}</th><th class="n">{t["lg-scope"]}</th></tr></thead><tbody>')
    days = tokens = 0
    for n, r in enumerate(rows):
        day = to_day(r['date'])
        date = f'<td class="m mut">{t.short(day) if day else esc(r["date"])}</td>'
        if n == 0:
            w(f'<tr><td></td>{date}<td class="wide"><b>{t["lg-start"]}</b><p class="mut">{t["lg-start-text"]}</p></td>'
              f'<td></td><td></td><td></td><td></td><td class="n tot">{esc(r["scope"])}</td></tr>')
            continue
        delta = int(r['scope']) - int(rows[n - 1]['scope'])
        cell_d, n_d = price(r['days'], lambda v: t.pl('n-days', v))
        cell_t, n_t = price(r['tokens'], t.tokens)
        days, tokens = days + n_d, tokens + n_t
        what = f'<b>{esc(r["what"])}</b>' if r['what'] != '-' else f'<b>{t["lg-unknown"]}</b><p class="mut">{t["lg-unknown-text"]}</p>'
        w(f'<tr><td class="m id">{esc(r["decision"]) if r["decision"] != "-" else n}</td>{date}<td class="wide">{what}</td>'
          f'<td>{t.t.get("by-" + r["by"], "–")}</td>'
          + (f'<td class="n{" c-ok" if delta < 0 else ""}">{signed(delta, str(abs(delta)))}</td>' if delta
             else f'<td class="n mut">{t["lg-swap"]}</td>')
          + f'{cell_d}{cell_t}<td class="n tot">{esc(r["scope"])}</td></tr>')
    if c.lag:                           # the scope moved and the ledger does not say why yet
        delta = c.n_scope - int(rows[-1]['scope'])
        w(f'<tr class="lag"><td class="m id">!</td><td class="m">{t.short(c.today)}</td><td class="wide"><b>{t["lg-lag"]}</b>'
          f'<p>{t["lg-lag-text"]}</p></td><td></td><td class="n">{signed(delta, str(abs(delta)))}</td><td></td><td></td>'
          f'<td class="n tot">{c.n_scope}</td></tr>')
    total = c.n_scope - c.start
    w(f'<tr class="sum"><td></td><td class="m mut">{t["g-today"]}</td><td class="wide"><b>{t.pl("lg-sum", changes)}</b></td><td></td>'
      f'<td class="n">{signed(total, str(abs(total)))}</td><td class="n">{signed(days, t.pl("n-days", abs(days)))}</td>'
      f'<td class="n">{signed(tokens, t.tokens(abs(tokens)))}</td><td class="n tot">{c.n_scope}</td></tr></tbody></table></div>')
    cited = {r['decision'] for r in rows}
    others = sum(dec['id'] not in cited for dec in c.decisions)
    more = t.pl('lg-others', others) if others else ''
    if more and c.doc:
        more = f'<a href="{c.doc("decisions.md")}">{more}</a>'
    w(f'<p class="mut small note">{t["lg-note"]} {more}</p>')
    w(f'<div class="panel ask"><div>{k(t["lg-ask-k"])}<p>{t["lg-ask-text"]}</p></div>{say(t, t["lg-ask"], t["copy-q"])}</div></section>')
    return '\n'.join(o)


def backlog_block(c):
    """What was left for later: the open rows of the backlog, by the phase they come back in."""
    t, o = c.t, []
    w = o.append
    closed = collections.Counter(b['status'] for b in c.backlog)
    w('<section class="blk wrap" id="dk-backlog">' + head(
        t, t['bl-title'], ' · '.join((t.pl('bl-open', len(c.open_items)), t.pl('bl-done', closed['done']),
                                      t.pl('bl-dropped', closed['dropped']))), t['bl-lede']))
    if not c.open_items:
        w(f'<p class="empty">{t["no-backlog"]}</p>')
    else:
        order = [p['id'] for p in c.phases]
        names = {p['id']: f'{p["id"]} {p["name"]}' for p in c.phases}
        groups = {}
        for b in c.open_items:
            groups.setdefault(b['to_phase'], []).append(b)
        w(f'<div class="scroll"><table class="bl"><thead><tr><th>{t["item"]}</th><th>{t["bl-from"]}</th>'
          f'<th>{t["from-to"]}</th><th>{t["reason"]}</th></tr></thead><tbody>')
        for phase in sorted(groups, key=lambda x: order.index(x) if x in order else len(order)):
            where = t['bl-end'] if phase == 'end-of-phase' else t['bl-back'].format(phase=esc(names.get(phase, phase)))
            w(f'<tr class="grp"><td colspan="4">{k(where + " · " + str(len(groups[phase])), "info")}</td></tr>')
            for b in groups[phase]:
                w(f'<tr><td class="wide"><b>{esc(b["item"])}</b><div class="sub m">{esc(b["id"])}'
                  + (f' · {esc(b["rows"])}' if b['rows'] not in ('', '-') else '') + '</div></td>'
                  f'<td class="mut">{esc(b["task_set"])}<div class="sub m">'
                  f'{t.short(to_day(b["date"])) if to_day(b["date"]) else esc(b["date"])}</div></td>'
                  f'<td class="m">{esc(b["from_phase"])} → <b>{t["bl-end-of"] if phase == "end-of-phase" else esc(phase)}</b></td>'
                  f'<td class="wide mut">{esc(b["reason"])}</td></tr>')
        w('</tbody></table></div>')
    dropped = [b for b in c.backlog if b['status'] == 'dropped']
    if dropped:
        w(f'<details class="more"><summary>{t.pl("bl-dropped-list", len(dropped))}</summary><ul>' + ''.join(
            f'<li class="it"><span class="mk mk-out"></span><span class="nm">{esc(b["item"])}'
            f'<span class="why">{esc(b["reason"])}</span></span><span class="tg">{esc(b["closed_by"])}</span></li>'
            for b in dropped) + '</ul></details>')
    w('</section>')
    return '\n'.join(o)


def items_block(c):
    """Every row of the inventory, with filters; the page's script fills the table."""
    t = c.t
    opts = lambda pairs: f'<option value="">{t["all"]}</option>' + ''.join(
        f'<option value="{esc(key)}">{esc(v)}</option>' for key, v in pairs)
    return ('<section class="blk wrap" id="dk-items">' + head(t, t['items'], t.pl('n-rows', len(c.items)), t['items-lede'])
            + '<div class="filters">'
            f'<select id="dk-track" aria-label="{t["track"]}">{opts(c.cfg["tracks"].items())}</select>'
            f'<select id="dk-phase" aria-label="{t["phase"]}">{opts((p["id"], p["id"] + " " + p["name"]) for p in c.phases)}</select>'
            f'<select id="dk-state" aria-label="{t["status"]}">{opts((s, t[s]) for s in STATES + ["out", "na"])}</select>'
            f'<input id="dk-q" type="search" placeholder="{t["search"]}" aria-label="{t["search"]}">'
            '<span class="count m" id="dk-count" aria-live="polite"></span></div>'
            f'<div class="scroll box"><table><thead><tr><th>{t["id"]}</th><th>{t["item"]}</th><th>{t["track"]}</th>'
            f'<th>{t["area"]}</th><th>{t["phase"]}</th><th>{t["status"]}</th></tr></thead>'
            f'<tbody id="dk-rows"></tbody></table></div><noscript><p class="mut">{t["no-js"]}</p></noscript></section>')


def jumps(t, *pairs):
    """The band under the top of a view, with a link to each of its blocks."""
    return (f'<div class="since"><nav class="wrap jumps" aria-label="{t["in-view"]}">{k(t["in-view"])}'
            + ''.join(f'<a class="jump" href="#dk-{anchor}">{t[key]}</a>' for anchor, key in pairs) + '</nav></div>')


def view_scope(c):
    t = c.t
    changes = len(c.ledger) - 1
    line = (t.pl('sv-h', len(c.phases), n_items=t.pl('n-items', c.n_scope)) + ' '
            + (t.pl('sv-h-changed', changes, start=c.start) if changes else t['sv-h-same']))
    return (f'<section class="view" id="dk-scope"><div class="hero"><div class="wrap hero-in"><div class="hero-main">'
            f'{k(t["v-scope"] + " · " + t.pl("lg-count", changes))}<h1>{line}</h1></div></div></div>'
            + jumps(t, ('deal', 'dl-title'), ('map', 'mp-title'), ('ledger', 'lg-title'), ('backlog', 'bl-title'), ('items', 'items'))
            + deal_block(c) + map_block(c) + ledger_block(c) + backlog_block(c) + items_block(c) + '</section>')


# -------------------------------------------------- the view "Cost and trust"

def fig(label, big, note, tone=''):
    """A figure under a rule: its caption, the number, a sentence."""
    return f'<div class="fig">{k(label, tone)}<span class="big">{big}</span><span class="fsub">{note}</span></div>'


def cost_block(c, weeks=12):
    """Tokens and what they would cost: the totals, each week, and what the agent spent them on."""
    t, S, o = c.t, c.sessions, []
    w = o.append
    w('<section class="blk wrap" id="dk-tokens">' + head(
        t, t['ct-title'], t['ct-k'].format(date=t.short(S[0]['at'].date())) if S else '', t['ct-lede']))
    if not S:
        w(f'<p class="empty">{t["w-none"]}</p></section>')
        return '\n'.join(o)
    minutes = sum(to_num(r.get('agent_minutes')) for r in S)
    w('<div class="figs">' + fig(t['ct-used'], t.tokens(c.tokens), t['w-out'].format(
        o=t.tokens(sum(to_num(r.get('output_tokens')) for r in S)), t=round(sum(to_num(r.get('turns')) for r in S)))))
    if c.cost is not None:
        w(fig(t['ct-api'], '≈ ' + t.usd(c.cost), t['ct-api-note']))
    w(fig(t['ct-per'], t.tokens(c.tokens / c.n_done) if c.n_done else '–', t['ct-per-note'] if c.n_done else t['sg-cost-early']))
    w(fig(t['w-time'], f'{int(minutes // 60)}h {int(minutes % 60):02d}min',
          t.pl('n-sessions', len(S)) + ', ' + t['w-avg'].format(m=round(minutes / len(S)))) + '</div>')

    monday = c.today - datetime.timedelta(days=c.today.weekday())
    per = collections.Counter()
    for r in S:
        day = r['at'].date()
        per[day - datetime.timedelta(days=day.weekday())] += to_num(r.get('tokens'))
    span = [monday - datetime.timedelta(days=7 * n) for n in range(weeks - 1, -1, -1)]
    top = max(per[wk] for wk in span) or 1
    w(f'<div class="chart-row"><div class="panel"><div class="chart-h">{k(t["ct-weeks"])}{k(t["ct-weeks-k"].format(n=weeks))}</div>'
      f'<div class="scroll"><div class="wks" role="img" aria-label="{esc(t["ct-weeks"])}: '
      + esc(', '.join(f'{t.short(wk, year=False)} {t.tokens(per[wk])}' for wk in span if per[wk])) + '">'
      + ''.join(f'<div class="wk"><div class="wk-b"><b>{t.tokens(per[wk]) if per[wk] else ""}</b>'
                f'<span class="wkbar" style="height:{round(130 * per[wk] / top) if per[wk] else 1}px"></span></div>'
                f'<i>{t.short(wk, year=False)}</i></div>' for wk in span) + '</div></div></div>')

    # Where the tokens went, for the sessions that measured it (scripts/sessions.py).
    measured = [r for r in S if str(r.get('build') or '').isdigit()]
    w(f'<div class="panel split">{k(t["sp-title"])}')
    if measured:
        total = sum(to_num(r.get('tokens')) for r in measured) or 1
        parts = {key: sum(to_num(r.get(key)) for r in measured) for key in ('build', 'check', 'fix')}
        parts['plan'] = max(0, total - sum(parts.values()))
        w('<div class="sgs tall">' + ''.join(f'<span class="sq-{key}" style="flex:{v:.0f}"></span>' for key, v in parts.items() if v)
          + '</div>' + ''.join(
              f'<div class="sp"><span class="sq sq-{key}"></span><span>{t["sp-" + key]}<span class="why">{t["sp-" + key + "-d"]}</span></span>'
              f'<b class="m">{t.tokens(v)}</b><span class="m mut">{round(100 * v / total)}%</span></div>' for key, v in parts.items()))
        if len(measured) < len(S):
            w(f'<p class="mut small">{t.pl("sp-unmeasured", len(S) - len(measured))}</p>')
    else:
        w(f'<p class="mut">{t["sp-none"]}</p>')
    w('</div></div>')
    if c.cost is not None:
        w(f'<p class="mut small note">{t["w-cost-note"]}</p>')
    w('</section>')
    return '\n'.join(o)


def left_block(c):
    """How much is left to spend, by what an item has cost so far, and the tasks that cost the most."""
    t, S, o = c.t, c.sessions, []
    w = o.append
    left = c.n_scope - c.n_done
    w('<section class="blk wrap" id="dk-left">' + head(t, t['lf-title'], t.pl('lf-k', left)) + '<div class="chart-row">')
    w(f'<div class="read">{k(t["lf-finish"])}')
    if S and c.n_done and left:
        per, days = c.tokens / c.n_done, c.fc['days']
        low, high = (per * left * days[key] / days['likely'] if days['likely'] else per * left for key in ('low', 'high'))
        w(f'<span class="big">≈ {t.tokens(per * left)}</span><p>{t["lf-range"].format(low=t.tokens(low), high=t.tokens(high))}'
          + (' ' + t['lf-usd'].format(v=t.usd(c.cost / c.n_done * left)) if c.cost is not None else '') + '</p>'
          f'<p class="mut small">{t.pl("lf-note", left, per=t.tokens(per))}</p>')
    else:
        w(f'<p class="mut">{t["lf-done"] if not left else t["lf-early"]}</p>')
    w(f'</div><div class="panel">{k(t["lf-tasks"])}')
    tasks = collections.defaultdict(lambda: [0, 0])
    for r in S:
        task = tasks[r.get('task') or '-']
        task[0] += to_num(r.get('tokens'))
        task[1] += 1
    ranked = sorted(tasks.items(), key=lambda kv: -kv[1][0])[:5]
    if ranked:
        w(''.join(f'<div class="task"><div class="task-h"><span class="m">{esc(name)}</span><b class="m">{t.tokens(v)}</b></div>'
                  f'<div class="meter"><span style="width:{100 * v / (ranked[0][1][0] or 1):.0f}%"></span></div>'
                  f'<span class="mut small">{t.pl("n-sessions", n)}</span></div>' for name, (v, n) in ranked)
          + f'<p class="mut small">{t["lf-tasks-note"]}</p>')
    else:
        w(f'<p class="mut">{t["w-none"]}</p>')
    w('</div></div></section>')
    return '\n'.join(o)


SEVERITIES = ['critical', 'high', 'medium', 'low', 'info']


def trust_block(c, days=30):
    """What stands behind an item called done: the tests, the code review, security, and what waits for a second look."""
    t, s, o = c.t, c.security, []
    kind = c.last_tests.split(' ')[0]
    tested = [r['tests'] for r in c.sessions if (r.get('tests') or '').split(' ')[0] in ('pass', 'fail')]
    o.append(fig(t['tr-1'], esc(tests_label(t, c.last_tests)) if kind != 'none' else '–',
                 t['tr-1-note'].format(a=sum(x.startswith('pass') for x in tested), b=len(tested)) if tested
                 else t['w-tests-none'], {'pass': 'ok', 'fail': 'bad', 'stale': 'warn'}.get(kind, '')))
    first = c.today - datetime.timedelta(days=days - 1)
    recent = [r for r in c.reviews if to_day(r.get('date')) and first <= to_day(r['date']) <= c.today]
    files, read = (sum(to_num(r.get(key)) for r in recent) for key in ('files', 'reviewed'))
    o.append(fig(t['tr-2'], t.pl('n-reviews', len(recent)),
                 t.pl('need-review', c.review_open) if c.review_open else
                 t['tr-2-note'].format(p=round(100 * read / files)) if files else t['tr-2-none'],
                 'bad' if c.review_open else 'ok' if recent else ''))
    worst = next((v for v in SEVERITIES if s['severity'][v]), None)
    o.append(fig(t['tr-3'], esc(t.pl('s-kpi-open', s['severity'][worst], sev=t['sev-word'][worst])) if worst
                 else t['s-kpi-none'],
                 esc(t['s-kpi-note'].format(nv=s['needs_validation'], d=s['age']) if s['age'] is not None else t['s-kpi-never']),
                 'bad' if worst in ('critical', 'high') else 'warn' if worst else 'ok'))
    again = [i for i in c.scope if i['state'] == 'review']
    o.append(fig(t['tr-4'], len(again), '; '.join(f'{esc(i["item"])} ({esc(i["review"])})' for i in again[:3])
                 + (' ' + t.pl('and-more', len(again) - 3) if len(again) > 3 else '') if again else t['tr-4-none'],
                 'warn' if again else 'ok'))
    ev = c.evidence
    o.append(fig(t['tr-5'], t['of'].format(a=ev['evidence'], b=ev['done']) if ev else '–',
                 ' '.join([t['tr-5-note']] + [t.pl(key, ev[n]) for key, n in (('tr-5-missing', 'missing'),
                                                                               ('tr-5-legacy', 'legacy')) if ev[n]])
                 if ev else t['tr-5-none'],
                 '' if not ev else 'bad' if ev['missing'] else 'warn' if ev['legacy'] else 'ok'))
    return ('<section class="blk wrap" id="dk-trust">' + head(t, t['tr-title'], t['tr-k'], t['tr-lede'])
            + '<div class="figs">' + ''.join(o) + '</div></section>')


def risks_block(c):
    """What could get in the way, worked out from the records, each with what to do about it."""
    t, risks = c.t, []
    if c.slip > c.margin:
        risks.append((t.pl('rk-late', c.slip), t['rk-late-why'], t['rk-late-do'], 'warn'))
    if c.start and c.n_scope > 1.2 * c.start:
        risks.append((t['rk-scope'].format(p=round(100 * (c.n_scope - c.start) / c.start)), t['rk-scope-why'], t['rk-scope-do'], 'warn'))
    if c.lag:
        risks.append((t['lg-lag'], t['rk-lag-why'], t['rk-lag-do'], 'warn'))
    old = [d for d in c.assumed if to_day(d['date']) and (c.today - to_day(d['date'])).days > 7]
    if old:
        risks.append((t.pl('rk-assumed', len(old)), t['rk-assumed-why'], t['rk-assumed-do'], 'warn'))
    if c.last_tests.startswith('fail'):
        risks.append((t['rk-tests'], t['rk-tests-why'], t['rk-tests-do'], 'bad'))
    loose = sum(not m['trigger'] for m in c.marks)
    if loose:
        risks.append((t.pl('rk-shortcuts', loose), t['rk-shortcuts-why'], t['rk-shortcuts-do'], 'warn'))
    ids = [p['id'] for p in c.current] + ['end-of-phase']
    held = sum(b['to_phase'] in ids for b in c.open_items)
    if held and c.current:
        risks.append((t.pl('rk-backlog', held), t['rk-backlog-why'], t['rk-backlog-do'], ''))
    if not c.security['last'] and any(p['status'] == 'done' for p in c.phases):
        risks.append((t['rk-audit'], t['rk-audit-why'], t['rk-audit-do'], ''))
    body = ''.join(f'<div class="risk"><div><b>{title}</b><p class="mut">{why}</p></div>'
                   f'<div>{k(t["rk-do"], tone)}<p>{do}</p></div></div>' for title, why, do, tone in risks)
    return ('<section class="blk wrap" id="dk-risks">' + head(t, t['rk-title'], t.pl('rk-count', len(risks)), t['rk-lede'])
            + (f'<div class="rows">{body}</div>' if body else f'<p class="empty">{t["rk-none"]}</p>') + '</section>')


def sessions_block(c, days=30):
    """How the agent worked: the latest sessions of docs/dashboard/sessions.tsv and what they add up to."""
    t, o = c.t, []
    w = o.append
    first = c.today - datetime.timedelta(days=days - 1)
    rows = [r for r in c.sessions if r['at'].date() >= first]
    w('<section class="blk wrap" id="dk-sessions">' + head(t, t['w-title'], t['w-sub'].format(n=days)))
    if not rows:
        w(f'<p class="empty">{t["w-none"]}</p></section>')
        return '\n'.join(o)
    per_day = collections.Counter()
    for r in rows:
        per_day[r['at'].date()] += to_num(r.get('agent_minutes'))
    streak, d = 0, c.today if c.today in per_day else c.today - datetime.timedelta(days=1)
    while d in per_day:
        streak, d = streak + 1, d - datetime.timedelta(days=1)
    minutes = sum(per_day.values())
    reused, new = (round(sum(to_num(r.get(key)) for r in rows)) for key in ('reused', 'new'))
    longest = max(to_num(r.get('agent_minutes')) for r in rows) or 1
    busiest = max(per_day, key=per_day.get)
    w(f'<div class="chart-row"><div class="panel"><div class="scroll"><table><thead><tr><th>{t["w-task"]}</th>'
      f'<th class="n">{t["w-time-c"]}</th><th class="n">{t["w-tokens"]}</th><th class="n">{t["w-reuse-c"]}</th>'
      f'<th>{t["w-tests-c"]}</th></tr></thead><tbody>')
    for r in reversed(rows[-8:]):
        ru, nw = round(to_num(r.get('reused'))), round(to_num(r.get('new')))
        kind = (r.get('tests') or 'none').split(' ')[0]
        price = cost_of(r) if c.show_cost else None
        w(f'<tr><td class="wide"><b class="m">{esc(r.get("task", "-"))}</b>'
          f'<div class="sub">{r["at"]:%Y-%m-%d %H:%M} · {esc(r.get("agent", ""))} · {esc(r.get("model", ""))}</div>'
          f'<div class="meter"><span style="width:{100 * to_num(r.get("agent_minutes")) / longest:.0f}%"></span></div></td>'
          f'<td class="n">{round(to_num(r.get("agent_minutes")))} min</td>'
          f'<td class="n">{t.tokens(to_num(r.get("tokens")))}'
          + ('' if price is None else f'<div class="sub">{t.usd(price)}</div>') + '</td>'
          f'<td class="n">{"–" if ru + nw == 0 else f"{ru} / {ru + nw}"}</td>'
          f'<td>{chip(esc(tests_label(t, r.get("tests"))), {"pass": "ok", "fail": "bad", "stale": "warn"}.get(kind, "idle"))}</td></tr>')
    w('</tbody></table></div></div><div class="read">' + ''.join(
        f'<div class="fact"><span>{a}</span><b>{b}</b></div>' for a, b in (
            (t['w-active-days'], f'{len(per_day)} · ' + t['w-of-days'].format(p=round(100 * len(per_day) / days), n=days)),
            (t['w-streak'], f'{streak} · ' + t['w-streak-n']),
            (t['w-busiest'], f'{t.short(busiest)} · {round(per_day[busiest])} min'),
            (t['w-longest'], f'{round(longest)} min'),
            (t['w-avg-c'], f'{round(minutes / len(rows))} min'),
            (t['w-reuse'], '–' if reused + new < 3 else f'{round(100 * reused / (reused + new))}% · '
             + t['w-reuse-n'].format(r=reused, n=new))))
      + f'<p class="mut small">{t["w-note"]}</p></div></div></section>')
    return '\n'.join(o)


def shortcuts_block(c):
    """The ledger of the deliberate shortcuts: every `shortcut:` comment of the code."""
    t, marks = c.t, c.marks
    missing = sum(not s['trigger'] for s in marks)
    o = ['<section class="blk wrap" id="dk-debt">' + head(t, t['d-title'], t.pl('d-count', len(marks)))]
    if not marks:
        o.append(f'<p class="empty">{t["d-none"]}</p></section>')
        return '\n'.join(o)
    o.append('<p class="lede">' + t['d-lead'].format(n=len(marks)) + (t['d-missing'].format(n=missing) if missing else '') + '</p>')
    o.append(f'<div class="scroll"><table><thead><tr><th>{t["d-where"]}</th><th>{t["d-what"]}</th>'
             f'<th>{t["d-when"]}</th></tr></thead><tbody>')
    for s in sorted(marks, key=lambda s: (bool(s['trigger']), s['file'], s['line'])):
        when = esc(s['trigger']) if s['trigger'] else chip(t['d-no-trigger'], 'bad')
        o.append(f'<tr><td class="id m">{esc(s["file"])}:{s["line"]}</td><td class="wide">{esc(s["limit"])}</td>'
                 f'<td class="wide mut">{when}</td></tr>')
    o.append('</tbody></table></div></section>')
    return '\n'.join(o)


def security_data(today):
    """The register of docs/security (scripts/security.py), with what the
    page needs: open findings by severity, fixes, the last audit."""
    import security
    s = security.summary()
    days = []
    for f in s['findings']:
        if f['status'] == 'fixed':
            try:
                closed = datetime.date.fromisoformat(f['closed'][:10])
                days.append((closed - datetime.date.fromisoformat(f['found'])).days)
            except ValueError:
                pass
    s['fixed'] = sum(f['status'] == 'fixed' for f in s['findings'])
    s['fix_days'] = round(sum(days) / len(days)) if days else None
    s['age'] = s['commits'] = None
    if s['last']:
        try:
            s['age'] = (today - datetime.date.fromisoformat(s['last']['date'])).days
        except ValueError:
            pass
        if re.fullmatch(r'[0-9a-f]{7,40}', s['last']['commit'] or ''):
            try:
                out = subprocess.run(['git', '-C', str(ROOT), 'rev-list', '--count', f'{s["last"]["commit"]}..HEAD'],
                                     capture_output=True, text=True)
                s['commits'] = int(out.stdout.strip()) if out.returncode == 0 else None
            except (OSError, ValueError):
                pass
    first = today - datetime.timedelta(days=29)
    s['prs'] = [f for f in s['findings'] if f['source'].startswith('PR') and f['found'] >= first.isoformat()]
    return s


def security_block(c):
    """Security: what is open, the audits, and the findings of the pull requests."""
    t, s = c.t, c.security

    def moment(m):
        return t['m-phase'].format(p=m[6:]) if m.startswith('phase ') else t.t.get('m-' + m, m)

    def kpi(label, value, note='', cls=''):
        return (f'<div class="kpi"><div class="label">{label}</div><div class="value{cls}">{value}</div>'
                + (f'<div class="note">{esc(note)}</div>' if note else '') + '</div>')
    o = ['<section class="blk wrap" id="dk-sec">' + head(t, t['s-title'], t['s-sub']) + '<div class="panel">']
    confirmed = sum(s['severity'].values())
    worst = [f'{s["severity"][v]} {t["sev-word"][v]}' for v in SEVERITIES if s['severity'][v]]
    o.append('<div class="kpis">')
    o.append(kpi(t['s-open'], confirmed, ' · '.join(worst), ' bad' if s['severity']['critical'] + s['severity']['high'] else ''))
    o.append(kpi(t['s-nv'], s['needs_validation'], t['s-nv-note']))
    o.append(kpi(t['s-fixed'], s['fixed'], t['s-fix-time'].format(n=s['fix_days']) if s['fix_days'] is not None else '',
                 ' ok' if s['fixed'] else ''))
    last = s['last']
    if last:
        units = int(last['units']) if last['units'].isdigit() else 0
        covered = int(last['covered']) if last['covered'].isdigit() else 0
        share = f'{round(100 * covered / units)}%' if units else '–'
        o.append(kpi(t['s-cov'], f'{share} <small>{covered} / {units}</small>', t['s-cov-note']))
        note = t['s-last-note'].format(profile=t.t.get('p-' + last['profile'], last['profile']).lower(),
                                       moment=moment(last['moment'])[:1].lower() + moment(last['moment'])[1:], c=s['commits'])
        if s['commits'] is None:            # the commit is not in this clone
            note = note.split(' · ')[0]
        o.append(kpi(t['s-last'], t.day(datetime.date.fromisoformat(last['date'])), note, ' small'))
        if (last.get('report') or '').startswith('https://'):
            o[-1] = o[-1][:-len('</div>')] + f'<div class="note"><a href="{esc(last["report"])}">{t["s-open-report"]}</a></div></div>'
    o.append('</div>')
    if not last:
        o.append(f'<p class="mut">{t["s-never"]}</p>')
    if confirmed or s['needs_validation']:
        total = confirmed + s['needs_validation']
        segs = ''.join(f'<span class="seg s-{v}" style="width:{100 * s["severity"][v] / total:.2f}%" '
                       f'title="{esc(t["sev-" + v])}: {s["severity"][v]}"></span>' for v in SEVERITIES if s['severity'][v])
        if s['needs_validation']:
            segs += (f'<span class="seg s-nv" style="width:{100 * s["needs_validation"] / total:.2f}%" '
                     f'title="{esc(t["sev-nv"])}: {s["needs_validation"]}"></span>')
        aria = ', '.join(f'{t["sev-" + v]}: {s["severity"][v]}' for v in SEVERITIES) + f', {t["sev-nv"]}: {s["needs_validation"]}'
        o.append(f'<h3>{t["s-by-sev"]}</h3><div class="bar" role="img" aria-label="{esc(aria)}">{segs}</div>')
        o.append('<ul class="legend">' + ''.join(
            f'<li><span class="key s-{v}"></span>{esc(t["sev-" + v])} <b>{s["severity"][v]}</b></li>' for v in SEVERITIES)
            + f'<li><span class="key s-nv"></span>{esc(t["sev-nv"])} <b>{s["needs_validation"]}</b></li></ul>')
        rank = {v: n for n, v in enumerate(SEVERITIES + ['-'])}
        o.append(f'<h3>{t["s-open-list"]}</h3><div class="scroll"><table><thead><tr><th>{t["id"]}</th>'
                 f'<th>{t["s-class"]}</th><th>{t["s-sev"]}</th><th>{t["s-backlog"]}</th><th>{t["s-found"]}</th>'
                 '</tr></thead><tbody>')
        for f in sorted(s['open'], key=lambda f: (rank.get(f['severity'], 9), f['id'])):
            sev = f['severity'] if f['verdict'] == 'confirmed' else 'nv'
            source = '' if f['source'].startswith('audit') else f' <span class="mut">({esc(f["source"])})</span>'
            o.append(f'<tr><td class="id m">{esc(f["id"])}</td><td class="wide">{esc(f["class"])}'
                     f'<div class="sub">{esc(f["where"])}</div></td>'
                     f'<td><span class="sev {esc(sev)}">{esc(t["sev-" + sev] if "sev-" + sev in t.t else sev)}</span></td>'
                     f'<td>{esc(f["backlog"])}</td><td>{esc(f["found"])}{source}</td></tr>')
        o.append('</tbody></table></div>')
    elif last:
        o.append(f'<p class="mut">{t["s-none"]}</p>')
    if s['audits']:
        o.append(f'<h3>{t["s-audits"]}</h3><div class="scroll"><table><thead><tr><th>{t["date"]}</th>'
                 f'<th>{t["s-when"]}</th><th>{t["s-profile"]}</th><th>{t["s-scope"]}</th><th class="n">{t["s-cov-c"]}</th>'
                 f'<th class="n">{t["s-conf-c"]}</th><th class="n">{t["s-nv-c"]}</th><th class="n">{t["s-rej-c"]}</th>'
                 f'<th>{t["status"]}</th><th>{t["s-report"]}</th></tr></thead><tbody>')
        for a in reversed(s['audits'][-8:]):
            url = a.get('report') or '-'
            link = (f'<a href="{esc(url)}">{t["s-open-report"]}</a>' if url.startswith('https://')
                    else '<span class="mut">-</span>')
            o.append(f'<tr><td class="mut">{esc(a["date"])}</td><td>{esc(moment(a["moment"]))}</td>'
                     f'<td>{esc(t.t.get("p-" + a["profile"], a["profile"]))}</td>'
                     f'<td>{esc(t.t.get("sc-" + a["scope"], a["scope"]))}</td>'
                     f'<td class="n">{esc(a["covered"])} / {esc(a["units"])}</td><td class="n">{esc(a["confirmed"])}</td>'
                     f'<td class="n">{esc(a["needs_validation"])}</td><td class="n">{esc(a["rejected"])}</td>'
                     f'<td>{chip(esc(t.t.get("a-" + a["status"], a["status"])), "ok" if a["status"] == "complete" else "bad")}</td>'
                     f'<td>{link}</td></tr>')
        o.append('</tbody></table></div>')
    o.append(f'<h3>{t["s-prs"]} <span class="mut small">{t["w-sub"].format(n=30)}</span></h3>')
    prs = s['prs']
    if prs:
        o.append('<p>' + esc(t['s-prs-text'].format(n=len(prs), f=sum(f['status'] == 'fixed' for f in prs),
                                                   nv=sum(f['verdict'] == 'needs_validation' for f in prs))) + '</p>')
    else:
        o.append(f'<p class="mut">{t["s-prs-none"]}</p>')
    o.append(f'<p class="mut small">{t["s-note"]}</p></div></section>')
    return '\n'.join(o)


REVIEW_SEVERITIES = ['critical', 'high', 'medium', 'low']
OUTCOMES = ['fixed', 'deferred', 'dismissed', 'open']


def review_block(c, days=30, weeks=8):
    """Code review (docs/dashboard/reviews.tsv, written by scripts/review.py record)."""
    t, today = c.t, c.today

    def num(row, key):
        return max(0, round(to_num(row.get(key))))
    first = today - datetime.timedelta(days=days - 1)
    rows = [r for r in c.reviews if to_day(r.get('date')) and first <= to_day(r['date']) <= today]
    o = ['<section class="blk wrap" id="dk-rev">' + head(t, t['r-title'], t['r-sub'].format(n=days), t['r-lead'])]
    if not rows:
        o.append(f'<p class="empty">{t["r-none"]}</p></section>')
        return '\n'.join(o)
    o.append('<div class="panel">')
    kpi = lambda label, value, note, cls='': (f'<div class="kpi"><div class="label">{label}</div>'
                                              f'<div class="value{cls}">{value}</div><div class="note">{note}</div></div>')
    files, reviewed = sum(num(r, 'files') for r in rows), sum(num(r, 'reviewed') for r in rows)
    local = [r for r in rows if r.get('source') == 'local']
    sev = {v: sum(num(r, v) for r in rows) for v in REVIEW_SEVERITIES}
    out = {v: sum(num(r, v) for r in local) for v in OUTCOMES}
    settled = out['fixed'] + out['deferred'] + out['dismissed']
    blocking = num(rows[-1], 'open_blocking')
    cov = round(100 * reviewed / files) if files else None
    o.append('<div class="kpis">')
    o.append(kpi(t['r-count'], len(rows), t['r-count-n'].format(ci=len(rows) - len(local), local=len(local))))
    o.append(kpi(t['r-cov'], '–' if cov is None else f'{cov}<small>%</small>', t['r-cov-n'],
                 '' if cov is None else ' ok' if cov == 100 else ' bad' if cov < 90 else ''))
    o.append(kpi(t['r-open'], blocking, t['r-open-n'], ' bad' if blocking else ' ok'))
    o.append(kpi(t['r-use'], f'{round(100 * (out["fixed"] + out["deferred"]) / settled)}<small>%</small>' if settled else '–',
                 t['r-use-n']))
    o.append(kpi(t['r-beh'], sum(num(r, 'behavior_changes') for r in rows), t['r-beh-n']))
    o.append('</div>')

    def stacked(counts, labels, prefix):
        total = sum(counts.values()) or 1
        segs = ''.join(f'<span class="seg {prefix}{key}" style="width:{100 * n / total:.2f}%" title="{esc(labels[key])}: {n}">'
                       '</span>' for key, n in counts.items() if n)
        aria = ', '.join(f'{labels[key]}: {n}' for key, n in counts.items())
        return (f'<div class="bar" role="img" aria-label="{esc(aria)}">{segs}</div><ul class="legend">'
                + ''.join(f'<li><span class="key {prefix}{key}"></span>{esc(labels[key])} <b>{n}</b></li>'
                          for key, n in counts.items()) + '</ul>')
    o.append('<div class="grid2">')
    o.append(f'<div><h3>{t["r-by-sev"]}</h3>{stacked(sev, {v: t["sev-" + v] for v in sev}, "s-")}</div>')
    o.append(f'<div><h3>{t["r-outcome"]}</h3>{stacked(out, {v: t["o-" + v] for v in out}, "o-")}</div>')
    o.append('</div><div class="grid2">')

    # Findings per week, stacked by severity; the last week ends today.
    start = today - datetime.timedelta(days=7 * weeks - 1)
    per_week = [dict.fromkeys(REVIEW_SEVERITIES, 0) for _ in range(weeks)]
    for r in c.reviews:
        d = to_day(r.get('date'))
        if d and start <= d <= today:
            for v in REVIEW_SEVERITIES:
                per_week[(d - start).days // 7][v] += num(r, v)
    top = max(sum(wk.values()) for wk in per_week) or 1
    cols = ''
    for n, wk in enumerate(per_week):
        spans = ''.join(f'<span class="s-{v}" style="height:{100 * wk[v] / top:.0f}%"></span>'
                        for v in reversed(REVIEW_SEVERITIES) if wk[v])
        label = (start + datetime.timedelta(days=7 * n)).isoformat()
        cols += f'<div class="col stack" title="{esc(label)}: {sum(wk.values())}">{spans}</div>'
    o.append(f'<div><h3>{t["r-per-week"]}</h3><div class="cols" role="img" aria-label="{t["r-per-week"]}">{cols}</div>'
             f'<div class="ends"><span>{esc(start.isoformat())}</span><span>{esc(today.isoformat())}</span></div></div>')

    cats = collections.Counter()
    for r in rows:
        for part in (r.get('categories') or '').split(','):
            name, _, n = part.partition(':')
            if name and n.isdigit():
                cats[name] += int(n)
    total = sum(cats.values())
    o.append(f'<div><h3>{t["r-by-cat"]}</h3>')
    if total:
        o.append(f'<div class="scroll"><table><thead><tr><th>{t["r-cat"]}</th><th class="n">{t["r-total"]}</th>'
                 f'<th class="n">{t["r-share"]}</th></tr></thead><tbody>')
        for name, n in cats.most_common():
            o.append(f'<tr><td>{esc(t.t.get("c-" + name, name))}</td><td class="n">{n}</td>'
                     f'<td class="n">{round(100 * n / total)}%</td></tr>')
        o.append('</tbody></table></div>')
    else:
        o.append('<p class="mut">–</p>')
    o.append('</div></div>')

    o.append(f'<h3>{t["r-latest"]}</h3><div class="scroll"><table><thead><tr><th>{t["r-pr"]}</th><th>{t["date"]}</th>'
             f'<th>{t["r-where"]}</th><th class="n">{t["r-files"]}</th><th class="n">{t["r-cov-c"]}</th>'
             f'<th class="n">{t["r-note"].split(" = ")[0]}</th><th class="n">{t["r-beh-c"]}</th><th>{t["r-verdict"]}</th>'
             '</tr></thead><tbody>')
    for r in reversed(rows[-8:]):
        f, rv = num(r, 'files'), num(r, 'reviewed')
        counts = '·'.join(str(num(r, v)) for v in REVIEW_SEVERITIES)
        if num(r, 'open_blocking'):
            verdict, tone = t['r-blocked'], 'bad'
        elif r.get('source') == 'local' and num(r, 'fixed'):
            verdict, tone = t['r-fixed-all'], 'ok'
        elif sum(num(r, v) for v in REVIEW_SEVERITIES):
            verdict, tone = t['r-notes'], 'warn'
        else:
            verdict, tone = t['r-pass'], 'ok'
        pr = f'#{esc(r["pr"])}' if (r.get('pr') or '').isdigit() else f'<span class="mut">{esc((r.get("head") or "-")[:7])}</span>'
        o.append(f'<tr><td class="id m">{pr}</td><td class="mut">{esc(r.get("date", ""))}</td>'
                 f'<td>{t["r-ci"] if r.get("source") == "ci" else t["r-local"]}</td><td class="n">{rv} / {f}</td>'
                 f'<td class="n">{round(100 * rv / f) if f else 100}%</td><td class="n">{counts}</td>'
                 f'<td class="n">{num(r, "behavior_changes")}</td><td>{chip(esc(verdict), tone)}</td></tr>')
    o.append('</tbody></table></div>')
    o.append(f'<p class="mut small">{t["r-note"]}</p></div></section>')
    return '\n'.join(o)


def words_block(c):
    """The words of the page, said plainly."""
    t = c.t
    words = t['words'] + ([t['word-api']] if c.cost is not None else [])
    return ('<section class="blk wrap" id="dk-words">' + head(t, t['wd-title'], t.pl('wd-count', len(words)))
            + '<dl class="words">' + ''.join(f'<div><dt>{term}</dt><dd>{text}</dd></div>' for term, text in words)
            + '</dl></section>')


def view_cost(c):
    t, S = c.t, c.sessions
    if S:
        line = t.pl('ch-h', len(S), tokens=t.tokens(c.tokens)) + (
            ' ' + t['ch-per'].format(v=t.tokens(c.tokens / c.n_done)) if c.n_done else '')
        caption = t['v-cost'] + ' · ' + t.pl('n-sessions', len(S)) + ' ' + t['ch-since'].format(date=t.short(S[0]['at'].date()))
    else:
        line, caption = t['ch-none'], t['v-cost']
    return (f'<section class="view" id="dk-cost"><div class="hero"><div class="wrap hero-in"><div class="hero-main">'
            f'{k(caption)}<h1>{line}</h1></div></div></div>'
            + jumps(t, ('tokens', 'ct-title'), ('left', 'lf-title'), ('trust', 'tr-title'), ('risks', 'rk-title'),
                    ('sessions', 'w-title'), ('rev', 'r-title'), ('sec', 's-title'), ('words', 'wd-title'))
            + cost_block(c) + left_block(c) + trust_block(c) + risks_block(c) + sessions_block(c) + review_block(c)
            + security_block(c) + shortcuts_block(c) + words_block(c) + '</section>')


def render(c):
    """The content of the page, shared by the website and the hosted fragment.

    Three views under one top bar, in the order the maker asks: how the
    project is today and what waits for them, what was agreed and how it
    changed, what it costs and why to trust it. Without JavaScript the
    three come one below the other."""
    t = c.t
    prepare(c)
    o = [f'<div class="dk" lang="{t["html-lang"]}"><header class="top"><div class="wrap top-in">'
         f'<div class="brand"><b>{esc(c.cfg["title"])}</b>'
         + (f'<span>{md(c.goals["summary"])}</span>' if c.goals['summary'] else '')
         + f'</div><nav aria-label="{t["views"]}">'
         + ''.join(f'<a class="tab" href="#dk-{key}">{t["v-" + key]}</a>' for key in ('today', 'scope', 'cost'))
         + f'</nav><a href="#" id="dk-theme" role="button" data-label="{t["theme"]}" data-auto="{t["theme-auto"]}" '
         f'data-light="{t["theme-light"]}" data-dark="{t["theme-dark"]}">{t["theme"]}: {t["theme-light"]}</a>'
         '</div></header><main>',
         view_today(c), view_scope(c), view_cost(c), '</main><footer class="wrap">',
         f'<p class="foot">{t["sources"]}'
         + (f' <a href="https://github.com/{esc(c.cfg["repo"])}">{esc(c.cfg["repo"])}</a>.' if c.cfg.get('repo') else '')
         + (f' <a href="{esc(c.cfg["site"])}">{esc(c.cfg["site"])}</a>' if c.cfg.get('site') else '') + '</p>']
    o += [f'<p class="foot">{t[key]}</p>' for key in ('credits', 'credits-review', 'credits-security', 'credits-skills', 'credits-kit')]
    o.append('</footer></div>')
    states = STATES + ['out', 'na']
    data = {'tracks': c.cfg['tracks'], 'states': {s: t[s] for s in states}, 'of': t['of-word'],
            'rows': [{key: i[key] for key in ('id', 'track', 'area', 'item', 'phase', 'state', 'note')} for i in c.items]}
    # No `<` is left in the data, so that nothing in it can close or open a tag.
    blob = json.dumps(data, ensure_ascii=False, separators=(',', ':')).replace('<', '\\u003c')
    o.append(f'<script type="application/json" id="dk-data">{blob}</script><script>{JS}</script>')
    return '\n'.join(o)


# The page asks Google Fonts for the kit's two typefaces; `web_fonts = false`
# in config.toml leaves the request out and the system's fonts are used.
FONTS = ('@import url("https://fonts.googleapis.com/css2?family=Figtree:ital,wght@0,400;0,500;0,600;0,700;1,400'
         '&family=JetBrains+Mono:wght@400;500;700&display=swap");\n')

# The colours of the dark theme: once for the reader who chose it, once for
# "automatic" on a system that is dark.
DARK = """color-scheme: dark; --bg: #0A2A26; --band: #0E322D; --panel: #113832; --ink: #EAF6F0; --mut: #A3C1BA;
  --line: #1F4C45; --line2: #2F6159; --faint: #1F4C45; --blue: #A0BEF9; --blue-t: #A0BEF9; --green-t: #7FDDC0;
  --mint: #1C5B4D; --amber-t: #F0BC6E; --coral-t: #F29A88; --hero: #061E1B; --btn: #EAF6F0; --btn-t: #0A2A26;"""

CSS = """
/* The look of the kit: cream paper, ink green, hairlines and captions in small capitals.
   The top of each view is ink, with the sentence that sums it up. */
:root {
  color-scheme: light; --bg: #FFF9E9; --band: #F6EED6; --panel: #FFFFFF; --ink: #0C3B37; --mut: #4F6B67;
  --line: #E6DCC0; --line2: #C9BD9A; --faint: #E6DCC0; --blue: #3356A9; --blue-t: #3356A9; --sky: #A0BEF9;
  --green: #5BCCAB; --green-t: #17694F; --mint: #C1F5E1; --amber: #E9A23B; --amber-t: #8A5A0B; --coral: #E0644F;
  --coral-t: #B5432F; --hero: #0C3B37; --btn: #0C3B37; --btn-t: #FFF9E9;
  --sans: Figtree, "Segoe UI", system-ui, -apple-system, sans-serif;
  --mono: "JetBrains Mono", ui-monospace, Menlo, Consolas, monospace;
}
:root[data-theme="dark"] { /*DARK*/ }
@media (prefers-color-scheme: dark) { :root[data-theme="auto"] { /*DARK*/ } }
body { margin: 0; background: var(--bg); }
.dk { background: var(--bg); color: var(--ink); font: 15px/1.5 var(--sans); font-variant-numeric: tabular-nums;
  min-height: 100vh; -webkit-font-smoothing: antialiased; }
.dk *, .dk *::before, .dk *::after { box-sizing: border-box; }
.dk h1, .dk h2, .dk h3, .dk p, .dk ul, .dk ol, .dk dl, .dk dd { margin: 0; }
.dk ul, .dk ol { padding: 0; list-style: none; }
.dk a { color: var(--blue-t); } .dk a:hover { color: var(--ink); }
.dk :focus-visible { outline: 2px solid var(--blue); outline-offset: 2px; }
.dk code { font-family: var(--mono); font-size: .9em; }
.wrap { max-width: 1296px; margin: 0 auto; padding-inline: clamp(20px, 4vw, 48px); }
.k { font: 500 11px/1.45 var(--mono); letter-spacing: .08em; text-transform: uppercase; color: var(--mut); }
.lc { text-transform: none; } .m { font-family: var(--mono); } .mut { color: var(--mut); } .small { font-size: 13px; }
.sr { position: absolute; width: 1px; height: 1px; overflow: hidden; clip-path: inset(50%); white-space: nowrap; }
.c-ok, .k.c-ok { color: var(--green-t); } .c-info, .k.c-info { color: var(--blue-t); }
.c-warn, .k.c-warn { color: var(--amber-t); } .c-bad, .k.c-bad { color: var(--coral-t); }
.st { display: inline-flex; align-items: center; gap: 8px; font-size: 13.5px; line-height: 1.4; }
.dot { width: 9px; height: 9px; border-radius: 50%; flex: none; }
.t-ok { color: var(--green-t); } .t-ok .dot { background: var(--green); }
.t-info { color: var(--blue-t); } .t-info .dot { background: var(--blue); }
.t-warn { color: var(--amber-t); } .t-warn .dot { background: var(--amber); }
.t-bad { color: var(--coral-t); } .t-bad .dot { background: var(--coral); }
.t-idle { color: var(--mut); } .t-idle .dot { border: 1.5px solid var(--mut); }

/* The top bar and the top of each view. Their colours are the same in both themes. */
.top, .hero { background: var(--hero); color: #FFF9E9; --ink: #FFF9E9; --mut: #A9C4BF; --line: rgba(255, 249, 233, .28);
  --faint: rgba(255, 249, 233, .18); --green-t: #C1F5E1; --amber-t: #F0BC6E; --blue-t: #A0BEF9; --coral-t: #F29A88;
  --blue: #A0BEF9; }
.top-in { display: flex; flex-wrap: wrap; justify-content: space-between; align-items: center; gap: 6px 24px;
  padding-top: 14px; padding-bottom: 4px; }
.brand { display: flex; flex-wrap: wrap; align-items: baseline; gap: 2px 14px; min-width: 0; flex: 1 1 300px; }
.brand b { font-size: 17px; }
.brand span { font-size: 14px; color: var(--mut); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; max-width: min(62ch, 100%); }
.top nav { display: flex; flex-wrap: wrap; gap: 4px; }
.tab { display: inline-flex; align-items: center; min-height: 44px; padding: 0 14px; border-radius: 6px; font-size: 14.5px;
  font-weight: 600; text-decoration: none; color: var(--mut) !important; }
.tab:hover { color: var(--ink) !important; } .tab.on { background: rgba(255, 249, 233, .14); color: var(--ink) !important; }
#dk-theme { font: 500 11px/1.45 var(--mono); letter-spacing: .08em; text-transform: uppercase; color: var(--mut);
  text-decoration: none; border: 1px solid var(--line); border-radius: 6px; padding: 8px 10px; }
#dk-theme:hover { color: var(--ink); }
.hero { padding: 30px 0 44px; }
.hero-in { display: flex; flex-direction: column; gap: 36px; }
.hero-top { display: flex; flex-wrap: wrap; align-items: flex-end; gap: 28px 72px; }
.hero-main { flex: 999 1 560px; min-width: 0; max-width: 1000px; display: flex; flex-direction: column; gap: 16px; }
.hero-in > .hero-main { flex: none; }
.hero-main .k { color: var(--green-t); }
.hero h1 { font-size: clamp(28px, 3.4vw, 44px); line-height: 1.1; font-weight: 700; letter-spacing: -.025em; text-wrap: balance; }
.hero-side { flex: 1 1 280px; max-width: 360px; display: flex; flex-direction: column; gap: 16px; font-size: 16px;
  line-height: 1.45; padding-bottom: 6px; }
.cta { align-self: flex-start; display: inline-flex; align-items: center; min-height: 44px; padding: 0 18px; border-radius: 6px;
  background: #E9A23B; color: #0C3B37 !important; font-size: 14px; font-weight: 700; text-decoration: none; }
.prog { display: flex; flex-direction: column; gap: 14px; }
.phs { display: flex; flex-wrap: wrap; gap: 14px; }
.ph { min-width: 0; display: flex; flex-direction: column; gap: 8px; }
.ph .k { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; } .ph.here .k { color: var(--ink); }
.sgs { display: flex; gap: 3px; }
.sg { flex: 1; height: 12px; border-radius: 2px; min-width: 2px; background: var(--faint); }
.sg-done { background: var(--green); } .sg-review { background: var(--amber); }
.sg-started, .sg-partial { background: var(--sky); }
.lgd { display: flex; flex-wrap: wrap; gap: 6px 24px; color: var(--mut); }
.signs { display: grid; grid-template-columns: repeat(auto-fit, minmax(min(230px, 100%), 1fr)); gap: 28px 40px; }
.sign { display: flex; flex-direction: column; gap: 8px; padding-top: 16px; border-top: 1px solid var(--line);
  color: var(--ink) !important; text-decoration: none; }
.sign-h { display: flex; justify-content: space-between; align-items: baseline; gap: 12px; } .sign-h .st { font-weight: 600; }
.sign-n { font-size: 34px; line-height: 1.1; font-weight: 700; letter-spacing: -.02em; }
.sign-t { font-size: 14px; line-height: 1.45; color: var(--mut); }
.sign-l { font-size: 13px; font-weight: 600; color: var(--green-t); text-decoration: underline; text-underline-offset: 3px; }
.since { background: var(--band); border-bottom: 1px solid var(--line); }
.since-in { padding-top: 14px; padding-bottom: 14px; display: flex; flex-wrap: wrap; align-items: baseline; gap: 4px 18px; }
.since p { flex: 1 1 480px; font-size: 14.5px; }
.jumps { display: flex; flex-wrap: wrap; align-items: center; gap: 0 28px; }
.jump { display: inline-flex; align-items: center; min-height: 44px; font-size: 14px; font-weight: 600; text-decoration: none; }
.jump:hover { text-decoration: underline; } .jumps .jump { color: var(--ink); }

/* A block: its title over a rule, then its content. */
.blk { padding-top: 72px; }
.hd { display: flex; flex-wrap: wrap; align-items: baseline; justify-content: space-between; gap: 6px 24px;
  padding-bottom: 14px; border-bottom: 2px solid var(--ink); }
.h2 { font-size: clamp(24px, 2.6vw, 32px); line-height: 1.15; font-weight: 700; letter-spacing: -.02em; }
.dk .lede { max-width: 66ch; margin-top: 18px; font-size: 17px; line-height: 1.5; color: var(--mut); text-wrap: pretty; }
.dk .empty { margin-top: 24px; color: var(--mut); font-size: 16px; }
.dk .note { margin-top: 14px; max-width: 92ch; }
.panel { background: var(--panel); border: 1px solid var(--line); border-radius: 12px; padding: clamp(18px, 2.4vw, 26px);
  display: flex; flex-direction: column; gap: 16px; min-width: 0; }
.panel h3 { font-size: 15px; font-weight: 700; }
.blk > .panel { margin-top: 28px; } .blk > .panel.ask { margin-top: 36px; }
.dk .h3b { font-size: 26px; line-height: 1.2; font-weight: 700; letter-spacing: -.015em; margin: 8px 0; }
.scroll { overflow-x: auto; } .box { max-height: 560px; overflow-y: auto; }
.facts { display: grid; grid-template-columns: repeat(auto-fit, minmax(min(120px, 100%), 1fr)); gap: 12px 20px;
  padding-top: 18px; border-top: 1px solid var(--line); }
.facts div { display: flex; flex-direction: column; gap: 2px; } .facts b { font-size: 17px; }
.btn { min-height: 44px; padding: 0 18px; border-radius: 6px; border: 1px solid var(--btn); background: var(--btn);
  color: var(--btn-t); font: 600 14px var(--sans); cursor: pointer; }
.btn.alt { background: transparent; color: var(--ink); }
.dk:not(.js) [data-copy] { display: none; }
.say { display: flex; flex-wrap: wrap; align-items: center; gap: 10px 18px; background: var(--band); border-radius: 8px;
  padding: 12px 12px 12px 16px; margin-top: auto; }
.say .m { flex: 1 1 220px; font-size: 13px; line-height: 1.5; }

/* Today: now, your turn, the work. */
.now { margin-top: 28px; display: flex; flex-wrap: wrap; align-items: flex-start; gap: 28px 40px; }
.side-col { flex: 1 1 240px; min-width: 0; display: flex; flex-direction: column; gap: 8px; padding-top: 16px;
  border-top: 1px solid var(--ink); }
.side-col h3, .turn h3 { font-size: 19px; line-height: 1.25; font-weight: 700; }
.focus { flex: 2 1 440px; border: 2px solid var(--blue); gap: 18px; }
.focus-h { display: flex; flex-wrap: wrap; justify-content: space-between; align-items: center; gap: 6px 20px; }
.focus-h .st { font-size: 14.5px; font-weight: 700; }
.dk .steps { display: flex; flex-direction: column; gap: 6px; margin-top: 8px; } .steps .st { font-size: 15px; }
.turns { margin-top: 28px; display: grid; grid-template-columns: repeat(auto-fit, minmax(min(320px, 100%), 1fr)); gap: 20px; }
.turn { background: var(--panel); border: 1px solid var(--line); border-radius: 12px; padding: 22px 24px; display: flex;
  flex-direction: column; gap: 10px; }
.cols3 { margin-top: 32px; display: flex; flex-wrap: wrap; align-items: flex-start; gap: 36px 40px; }
.wcol { flex: 1 1 280px; min-width: 0; } .wcol.wide { flex: 1.5 1 380px; display: flex; flex-direction: column; gap: 20px; }
.wcol-h { display: flex; justify-content: space-between; align-items: baseline; gap: 12px; padding-bottom: 12px;
  border-bottom: 1px solid var(--ink); }
.wcol-h h3 { font-size: 18px; font-weight: 700; } .sub-h { margin-top: 28px; }
.li { display: flex; flex-direction: column; gap: 5px; padding: 14px 0; border-bottom: 1px solid var(--line); }
.li-t { display: flex; justify-content: space-between; align-items: baseline; gap: 12px; font-size: 15.5px; font-weight: 600; }
.li-d { font: 400 12px var(--mono); color: var(--mut); white-space: nowrap; }
.pad-t { padding-top: 14px; }

/* Lists of items, with the mark of each state. */
.it { display: flex; align-items: baseline; gap: 10px; padding: 10px 0; border-bottom: 1px solid var(--line);
  font-size: 14.5px; line-height: 1.4; }
.mk { width: 10px; height: 10px; border-radius: 50%; flex: none; }
.mk-done { background: var(--green); } .mk-review { background: var(--amber); } .mk-partial { background: var(--blue); }
.mk-started { border: 3px solid var(--blue); } .mk-missing { border: 1.5px solid var(--mut); }
.mk-out { border: 1.5px dashed var(--coral-t); } .mk-na { border: 1.5px dotted var(--mut); }
.nm { flex: 1; min-width: 0; } .why { display: block; font-size: 13px; color: var(--mut); }
.tg { font: 500 11px/1.4 var(--mono); color: var(--mut); border: 1px solid var(--line2); border-radius: 4px; padding: 1px 5px;
  white-space: nowrap; }
.more summary { cursor: pointer; padding: 10px 0; font-size: 14px; font-weight: 600; color: var(--blue-t); }

/* Scope and decisions. */
.deal { margin-top: 32px; display: flex; flex-wrap: wrap; align-items: flex-start; gap: 40px 72px; }
.deal-main { flex: 1.4 1 420px; min-width: 0; display: flex; flex-direction: column; gap: 28px; }
.deal-main > div { display: flex; flex-direction: column; gap: 10px; }
.deal > .panel { flex: 1 1 300px; gap: 12px; }
.lead { font-size: clamp(19px, 2vw, 25px); line-height: 1.3; font-weight: 600; letter-spacing: -.012em; text-wrap: pretty; }
.rules { display: flex; flex-direction: column; gap: 8px; }
.rules li { display: flex; align-items: baseline; gap: 10px; } .rules .m { font-size: 12px; color: var(--mut); }
.track-h { display: flex; justify-content: space-between; font-size: 14px; margin-bottom: 6px; }
#dk-map .lgd { margin-top: 18px; }
.map { margin-top: 28px; display: grid; grid-template-columns: repeat(auto-fit, minmax(min(250px, 100%), 1fr));
  gap: 36px 28px; align-items: start; }
.mp-h { display: flex; flex-direction: column; gap: 5px; padding-bottom: 14px; margin-bottom: 10px; border-bottom: 1px solid var(--ink); }
.mp h3 { font-size: 21px; line-height: 1.2; font-weight: 700; }
.chart-row { margin-top: 32px; display: flex; flex-wrap: wrap; align-items: flex-start; gap: 32px 48px; }
.chart-row > .panel { flex: 2.2 1 520px; }
.read { flex: 1 1 260px; min-width: 0; display: flex; flex-direction: column; gap: 10px; }
.rule-t { display: flex; flex-direction: column; gap: 6px; padding-top: 18px; margin-top: 8px; border-top: 1px solid var(--line); }
.chart-h { display: flex; flex-wrap: wrap; justify-content: space-between; align-items: baseline; gap: 8px 24px; }
.chart-h .lgd { gap: 4px 18px; }
.key-line { width: 16px; height: 3px; background: var(--ink); flex: none; }
.key-area { width: 12px; height: 12px; border-radius: 2px; background: var(--mint); border-top: 2px solid var(--green-t); flex: none; }
.key-dash { width: 16px; height: 0; border-top: 2px dashed var(--blue); flex: none; }
.burn { display: block; width: 100%; min-width: 600px; height: auto; }
.g-grid line { stroke: var(--line); } .ax { font: 11px var(--mono); fill: var(--mut); }
.axb { font: 700 11px var(--mono); fill: var(--ink); } .axb.c-info { fill: var(--blue-t); }
.g-done { fill: var(--mint); } .g-done-l { fill: none; stroke: var(--green-t); stroke-width: 2; }
.g-cone { fill: var(--sky); fill-opacity: .3; } .g-fc { fill: none; stroke: var(--blue); stroke-width: 2; stroke-dasharray: 6 4; }
.g-ahead { fill: none; stroke: var(--ink); stroke-width: 1.5; stroke-dasharray: 2 4; }
.g-scope { fill: none; stroke: var(--ink); stroke-width: 2.5; }
.g-today { stroke: var(--ink); stroke-dasharray: 3 3; } .g-planl { stroke: var(--mut); stroke-dasharray: 2 3; }
.g-gap { fill: none; stroke: var(--ink); } .g-mark { fill: var(--panel); stroke: var(--ink); stroke-width: 2; }
.g-end { fill: var(--blue); }

/* Tables. */
.dk table { border-collapse: collapse; width: 100%; font-size: 14.5px; }
.dk th { text-align: left; font: 500 11px/1.45 var(--mono); letter-spacing: .08em; text-transform: uppercase; color: var(--mut);
  padding: 0 10px 10px; border-bottom: 1px solid var(--ink); white-space: nowrap; }
.dk td { padding: 14px 10px; border-bottom: 1px solid var(--line); vertical-align: baseline; }
.dk th:first-child, .dk td:first-child { padding-left: 0; } .dk th:last-child, .dk td:last-child { padding-right: 0; }
.dk td.n, .dk th.n { text-align: right; white-space: nowrap; } .dk td.id { font-weight: 700; white-space: nowrap; } .dk td.m { white-space: nowrap; }
.dk td.wide { min-width: 220px; } .dk td p { font-size: 14px; } .sub { font-size: 12px; color: var(--mut); }
.lg, .bl { min-width: 860px; } .dk table.lg, .dk table.bl { margin-top: 40px; } .lg td.wide b { font-size: 16px; }
.dk td.tot { font: 700 16px var(--mono); }
.dk tr.sum td { border-top: 1px solid var(--ink); border-bottom: 2px solid var(--ink); font-weight: 700; }
.dk tr.lag td { background: var(--band); color: var(--amber-t); } .dk tr.lag td:first-child { padding-left: 10px; }
.dk tr.grp td { padding: 22px 0 8px; }
.ask { margin-top: 36px; flex-direction: row; flex-wrap: wrap; align-items: center; gap: 20px 48px; }
.ask > div:first-child { flex: 1.3 1 320px; display: flex; flex-direction: column; gap: 8px; }
.ask .say { flex: 1 1 300px; margin: 0; }
.filters { margin: 28px 0 16px; display: flex; flex-wrap: wrap; gap: 8px; align-items: center; }
.filters select, .filters input { font: inherit; font-size: 14px; min-height: 44px; padding: 0 12px; border-radius: 6px;
  border: 1px solid var(--line2); background: var(--panel); color: var(--ink); min-width: 0; max-width: 100%; }
.filters input { flex: 1 1 160px; } .count { color: var(--mut); font-size: 12px; margin-left: auto; }

/* Cost and trust. */
.figs { margin-top: 32px; display: grid; grid-template-columns: repeat(auto-fit, minmax(min(230px, 100%), 1fr)); gap: 28px 40px; }
.fig { display: flex; flex-direction: column; gap: 8px; padding-top: 16px; border-top: 1px solid var(--ink); min-width: 0; }
.big { font-size: 40px; line-height: 1.05; font-weight: 700; letter-spacing: -.025em; }
#dk-trust .big { font-size: 26px; line-height: 1.15; letter-spacing: -.015em; }
.fsub { font-size: 14.5px; color: var(--mut); }
.wks { display: flex; align-items: flex-end; gap: 6px; min-width: 540px; }
.wk { flex: 1; min-width: 0; display: flex; flex-direction: column; gap: 6px; font-family: var(--mono); text-align: center; }
.wk-b { height: 152px; display: flex; flex-direction: column; justify-content: flex-end; gap: 4px; border-bottom: 1px solid var(--line2); }
.wk b { font-size: 11px; white-space: nowrap; } .wk i { font-style: normal; font-size: 10.5px; color: var(--mut); white-space: nowrap; }
.wkbar { background: var(--ink); border-radius: 3px 3px 0 0; }
.chart-row > .split { flex: 1 1 300px; gap: 0; } .split > .k { margin-bottom: 14px; }
.sgs.tall { margin-bottom: 6px; } .sgs.tall span { height: 14px; border-radius: 2px; min-width: 2px; }
.sp { display: grid; grid-template-columns: 12px minmax(0, 1fr) auto 40px; gap: 0 12px; align-items: baseline; padding: 10px 0;
  border-bottom: 1px solid var(--line); }
.sp .mut { text-align: right; } .sq { width: 10px; height: 10px; border-radius: 2px; }
.sq-build { background: var(--ink); } .sq-check { background: var(--green); } .sq-fix { background: var(--coral); }
.sq-plan { background: var(--sky); } .split .small { margin-top: 12px; }
.task { display: flex; flex-direction: column; gap: 4px; padding: 10px 0; border-bottom: 1px solid var(--line); }
.task-h { display: flex; justify-content: space-between; gap: 12px; font-size: 13px; }
.task-h span { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.meter { height: 4px; border-radius: 2px; background: var(--line); }
.meter span { display: block; height: 100%; border-radius: 2px; background: var(--ink); }
.dk td .meter { margin-top: 6px; background: none; }
.rows { margin-top: 14px; }
.risk { display: grid; grid-template-columns: minmax(0, 1.4fr) minmax(0, 1fr); gap: 8px 48px; padding: 18px 0;
  border-bottom: 1px solid var(--line); }
.risk > div { display: flex; flex-direction: column; gap: 4px; } .risk b { font-size: 16px; }
.fact { display: flex; justify-content: space-between; gap: 12px; padding: 10px 0; border-bottom: 1px solid var(--line);
  font-size: 14px; color: var(--mut); }
.fact b { color: var(--ink); text-align: right; }
.kpis { display: grid; grid-template-columns: repeat(auto-fit, minmax(150px, 1fr)); gap: 18px 28px; }
.kpi { padding-top: 12px; border-top: 1px solid var(--ink); min-width: 0; }
.kpi .label { font: 500 11px/1.45 var(--mono); letter-spacing: .08em; text-transform: uppercase; color: var(--mut); }
.kpi .value { font-size: 28px; font-weight: 700; letter-spacing: -.02em; margin-top: 4px; }
.kpi .value.small { font-size: 18px; letter-spacing: 0; padding: 6px 0 2px; }
.kpi .value small { font-size: 14px; font-weight: 400; letter-spacing: 0; color: var(--mut); }
.kpi .value.ok { color: var(--green-t); } .kpi .value.bad, b.bad { color: var(--coral-t); }
.kpi .note { font-size: 13px; color: var(--mut); }
.grid2 { display: grid; grid-template-columns: repeat(auto-fit, minmax(min(320px, 100%), 1fr)); gap: 24px 40px; align-items: start; }
.grid2 > div { display: flex; flex-direction: column; gap: 10px; min-width: 0; }
.bar { display: flex; height: 12px; border-radius: 2px; overflow: hidden; background: var(--line); gap: 3px; min-width: 100px; }
.seg { min-width: 2px; }
.s-critical { background: var(--coral-t); } .s-high { background: var(--coral); } .s-medium { background: var(--amber); }
.s-low, .s-info { background: var(--line2); } .s-nv { background: var(--sky); }
.o-fixed { background: var(--green); } .o-deferred { background: var(--sky); } .o-dismissed { background: var(--line2); }
.o-open { background: var(--coral); }
.dk .legend { display: flex; flex-wrap: wrap; gap: 4px 16px; font-size: 13px; color: var(--mut); } .legend b { color: var(--ink); }
.key { display: inline-block; width: 9px; height: 9px; border-radius: 50%; margin-right: 6px; }
.sev { font-weight: 600; } .sev.critical, .sev.high { color: var(--coral-t); } .sev.medium, .sev.nv { color: var(--amber-t); }
.cols { display: flex; align-items: flex-end; gap: 4px; height: 110px; border-bottom: 1px solid var(--line2); }
.cols .col { flex: 1; height: 100%; display: flex; flex-direction: column-reverse; justify-content: flex-start; }
.cols .col span { display: block; width: 100%; border-radius: 2px; margin-top: 1px; }
.ends { display: flex; justify-content: space-between; font: 11px var(--mono); color: var(--mut); }
.dk .words { margin-top: 14px; display: grid; grid-template-columns: repeat(auto-fit, minmax(min(280px, 100%), 1fr)); gap: 0 40px; }
.words div { padding: 14px 0; border-bottom: 1px solid var(--line); } .words dt { font-weight: 700; }
.words dd { color: var(--mut); font-size: 14.5px; }
.dk footer { padding-top: 64px; padding-bottom: 48px; }
.dk .foot { color: var(--mut); font-size: 12.5px; max-width: 120ch; margin-top: 6px; }
.dk footer .foot:first-child { padding-top: 18px; border-top: 1px solid var(--line); }
/* With its script, the page shows one view at a time; on paper, all three. */
.dk.js .view:not(.on) { display: none; }
@media (max-width: 720px) { .risk { grid-template-columns: minmax(0, 1fr); } .blk { padding-top: 56px; } }
@media (max-width: 520px) { .top nav { gap: 0; margin: 0 -8px; } .tab { padding: 0 8px; font-size: 13.5px; } }
@media print { .dk.js .view:not(.on) { display: block; } #dk-theme, .btn, .filters, .top nav { display: none; } }
""".replace('/*DARK*/', DARK)

JS = """
(function () {
  var root = document.documentElement, dk = document.querySelector('.dk');
  // The theme: light unless the reader chose another; "automatic" follows the system.
  var a = document.getElementById('dk-theme'), order = ['light', 'dark', 'auto'];
  function get() { try { var v = localStorage.getItem('dk-theme'); return order.indexOf(v) < 0 ? 'light' : v; } catch (e) { return 'light'; } }
  function show(v) { root.setAttribute('data-theme', v); if (a) a.textContent = a.dataset.label + ': ' + a.dataset[v]; }
  show(get());
  if (a) a.addEventListener('click', function (e) {
    e.preventDefault();
    var v = order[(order.indexOf(get()) + 1) % 3];
    try { localStorage.setItem('dk-theme', v); } catch (err) {}
    show(v);
  });

  // The views: one at a time, and a link to a block opens the view that holds it.
  var views = [].slice.call(dk.querySelectorAll('.view')), tabs = [].slice.call(dk.querySelectorAll('.tab'));
  function go(id, scroll) {
    var el = id ? document.getElementById(id) : null, view = el && el.closest('.view');
    if (!view) return false;
    views.forEach(function (v) { v.classList.toggle('on', v === view); });
    tabs.forEach(function (tab) {
      var on = tab.getAttribute('href') === '#' + view.id;
      tab.classList.toggle('on', on);
      if (on) tab.setAttribute('aria-current', 'page'); else tab.removeAttribute('aria-current');
    });
    if (scroll) { if (el === view) window.scrollTo(0, 0); else el.scrollIntoView(); }
    return true;
  }
  dk.classList.add('js');
  if (!go(location.hash.slice(1), true)) go('dk-today', false);
  window.addEventListener('hashchange', function () { go(location.hash.slice(1), true) || go('dk-today', true); });
  dk.addEventListener('click', function (e) {
    var link = e.target.closest('a[href^="#dk-"]'), button = e.target.closest('[data-copy]');
    if (link && go(link.getAttribute('href').slice(1), true)) {
      e.preventDefault();
      // Its own entry in the history, so that the browser's Back returns to the view before.
      try { history.pushState(null, '', link.getAttribute('href')); } catch (err) {}
    }
    if (button) copy(button);
  });

  // A sentence for the agent goes to the clipboard, and the button says so for a moment.
  function copy(button) {
    var text = button.getAttribute('data-copy');
    button.dataset.label = button.dataset.label || button.textContent;
    function done() { button.textContent = button.dataset.done; setTimeout(function () { button.textContent = button.dataset.label; }, 1600); }
    function byHand() {
      var ta = document.createElement('textarea');
      ta.value = text; ta.setAttribute('readonly', ''); ta.style.position = 'fixed'; ta.style.opacity = '0';
      document.body.appendChild(ta); ta.select();
      try { if (document.execCommand('copy')) done(); } catch (err) {}
      document.body.removeChild(ta);
    }
    if (navigator.clipboard && navigator.clipboard.writeText) navigator.clipboard.writeText(text).then(done, byHand);
    else byHand();
  }

  // "Since your last visit": the browser keeps the day of the visit before this one.
  var since = document.getElementById('dk-since');
  if (since) try {
    var d = since.dataset, days = JSON.parse(d.days), now = new Date(), key = 'dk-seen:' + location.pathname;
    var today = now.getFullYear() + '-' + ('0' + (now.getMonth() + 1)).slice(-2) + '-' + ('0' + now.getDate()).slice(-2);
    var seen = JSON.parse(localStorage.getItem(key) || '{}');
    if (seen.cur !== today) { seen = { prev: seen.cur || '', cur: today }; localStorage.setItem(key, JSON.stringify(seen)); }
    if (/^\\d{4}-\\d{2}-\\d{2}$/.test(seen.prev)) {
      var sum = [0, 0, 0, 0], p = seen.prev.split('-');
      Object.keys(days).forEach(function (day) { if (day >= seen.prev) days[day].forEach(function (n, i) { sum[i] += n; }); });
      var unit = function (v, u) { return (v >= 100 ? String(Math.round(v)) : v.toFixed(1)).replace('.', d.dec) + u; };
      sum[3] = sum[3] >= 1e6 ? unit(sum[3] / 1e6, d.m) : sum[3] >= 1e3 ? unit(sum[3] / 1e3, d.k) : String(sum[3]);
      since.querySelectorAll('[data-s]').forEach(function (b) { b.textContent = sum[+b.dataset.s]; });
      document.getElementById('dk-since-k').textContent = d.label.replace('{date}',
        new Date(+p[0], p[1] - 1, +p[2]).toLocaleDateString(dk.lang || undefined, { day: 'numeric', month: 'short' }));
    }
  } catch (e) {}

  // Every item, with its filters.
  var data = JSON.parse(document.getElementById('dk-data').textContent);
  var body = document.getElementById('dk-rows'), count = document.getElementById('dk-count');
  var f = { track: document.getElementById('dk-track'), phase: document.getElementById('dk-phase'),
            state: document.getElementById('dk-state'), q: document.getElementById('dk-q') };
  function cell(tr, text, cls) { var td = document.createElement('td'); if (cls) td.className = cls; td.textContent = text; tr.appendChild(td); return td; }
  function draw() {
    var q = f.q.value.trim().toLowerCase(), n = 0, frag = document.createDocumentFragment();
    data.rows.forEach(function (r) {
      if (f.track.value && r.track !== f.track.value) return;
      if (f.phase.value && r.phase !== f.phase.value) return;
      if (f.state.value && r.state !== f.state.value) return;
      if (q && (r.id + ' ' + r.item + ' ' + r.area + ' ' + r.note).toLowerCase().indexOf(q) < 0) return;
      n += 1;
      var tr = document.createElement('tr');
      cell(tr, r.id, 'id m');
      var td = cell(tr, r.item, 'wide');
      if (r.note && r.note !== '-') { var s = document.createElement('div'); s.className = 'sub'; s.textContent = r.note; td.appendChild(s); }
      cell(tr, data.tracks[r.track] || r.track); cell(tr, r.area); cell(tr, r.phase);
      var st = document.createElement('span'), mk = document.createElement('span');
      st.className = 'st'; mk.className = 'mk mk-' + r.state;
      st.appendChild(mk); st.appendChild(document.createTextNode(data.states[r.state]));
      cell(tr, '').appendChild(st);
      frag.appendChild(tr);
    });
    body.replaceChildren(frag);
    count.textContent = n + ' ' + data.of + ' ' + data.rows.length;
  }
  Object.keys(f).forEach(function (name) { f[name].addEventListener(name === 'q' ? 'input' : 'change', draw); });
  draw();
})();
"""


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument('--out')
    ap.add_argument('--artifact')
    ap.add_argument('--record', action='store_true', help=argparse.SUPPRESS)   # before 2.0.0-alpha.2.4
    ap.add_argument('--check', action='store_true')
    ap.add_argument('--date')
    ap.add_argument('--no-prs', action='store_true')
    ap.add_argument('--scope', metavar='TEXT')
    ap.add_argument('--decision', metavar='D-nnn')
    ap.add_argument('--days', type=int)
    ap.add_argument('--by', choices=('maker', 'agent'))
    args = ap.parse_args()

    cfg = tomllib.loads((HERE / 'config.toml').read_text(encoding='utf-8'))
    cfg.setdefault('tracks', {'main': 'Main'})
    cfg.setdefault('title', 'Dashboard')
    cfg.setdefault('target', 'the target')
    t = Page(cfg.get('language', 'en'))
    try:
        tz = zoneinfo.ZoneInfo(cfg.get('timezone') or 'UTC')
    except (zoneinfo.ZoneInfoNotFoundError, ValueError):
        sys.exit(f'config.toml: unknown timezone "{cfg.get("timezone")}"')
    today = datetime.date.fromisoformat(args.date) if args.date else datetime.datetime.now(tz).date()
    t.year = today.year

    items = load_items(cfg['tracks'])
    phases = load_phases(items)
    backlog = read_tsv(ROOT / 'docs' / 'backlog' / 'deferred.tsv')
    fc = forecast(phases, today)
    totals = collections.Counter(i['state'] for i in items)
    in_scope = sum(totals[k] for k in STATES)
    if args.record:
        print('dashboard.py: --record is no longer needed: the history comes from git.', file=sys.stderr)
    if git_out('rev-parse', '--is-shallow-repository').strip() == b'true':
        print('warning: this clone of git is shallow, so the history of the dashboard misses the days before '
              'it: clone with the whole history (fetch-depth: 0 in a workflow, git fetch --unshallow here).',
              file=sys.stderr)
    ledger = load_scope(in_scope, today, lambda: start_scope(cfg['tracks']))
    if args.scope is not None:
        row = add_scope(args, ledger, in_scope, totals['done'], today)
        print(f'docs/dashboard/scope.tsv: the scope went from {ledger[-1]["scope"]} to {row["scope"]} items '
              f'({"no decision" if row["decision"] == "-" else row["decision"]}, by the {row["by"]}): {row["what"]}')
        return
    lag = scope_lag(ledger, in_scope)
    if lag and args.check:
        sys.exit(lag)
    # A phase to do with no number of days is left out of the forecast, which then moves to today.
    unestimated = [f'{p["id"]} ("{p["estimate"]}")' for p in phases if p['status'] != 'done' and p['days'] is None]
    if unestimated and args.check:
        sys.exit(f'docs/roadmap.md: the estimate of {", ".join(unestimated)} is not a number of days, so the '
                 'forecast leaves it out; write its days (a phase set aside is `paused` in phases.tsv, '
                 'and keeps its estimate)')
    if args.check:
        print(f'{len(items)} items, {len(phases)} phases, {len(backlog)} backlog rows: the sources agree')
        return
    prs, prs_source = load_prs(cfg.get('repo', ''), not args.no_prs)
    try:
        commit = subprocess.run(['git', '-C', str(ROOT), 'rev-parse', '--short', 'HEAD'],
                                capture_output=True, text=True).stdout.strip() or '-'
    except OSError:                 # git is not installed
        commit = '-'

    row = day_row(today, items, phases, backlog)
    days = [d for d in past(cfg['tracks'], tz) if d[0] <= today]
    changes = load_changes(days, snapshot_now(items, phases, backlog), today)

    import ponytail
    reviews = read_tsv(HERE / 'reviews.tsv') if (HERE / 'reviews.tsv').exists() else []
    decisions = load_decisions()
    c = types.SimpleNamespace(
        cfg=cfg, t=t, today=today, commit=commit, items=items, phases=phases, backlog=backlog, fc=fc, ledger=ledger,
        prs=prs, prs_source=prs_source, changes=changes, decisions=decisions, goals=load_goals(), reviews=reviews,
        # One point per day, the last; today is the working tree, committed or not.
        history=list({d: r for d, _, r in days if d < today}.values()) + [row],
        assumed=[d for d in decisions if 'assumed' in d['status'].lower()],
        sessions=load_sessions(tz, today), marks=ponytail.shortcuts(ROOT), security=security_data(today),
        show_cost=cfg.get('show_cost', True),
        # A critical or high finding left open in the last review holds the merge.
        review_open=max(0, round(to_num(reviews[-1].get('open_blocking')))) if reviews else 0)
    content = render(c)
    head = f'<title>{esc(cfg["title"])}</title>\n<style>{FONTS if cfg.get("web_fonts", True) else ""}{CSS}</style>'
    if args.out:
        path = pathlib.Path(args.out)
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(
            f'<!doctype html>\n<html lang="{t["html-lang"]}">\n<head>\n<meta charset="utf-8">\n'
            '<meta name="viewport" content="width=device-width, initial-scale=1">\n'
            '<meta name="color-scheme" content="light dark">\n'
            f'{head}\n</head>\n<body>\n{content}\n</body>\n</html>\n', encoding='utf-8')
    if args.artifact:
        path = pathlib.Path(args.artifact)
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(head + '\n' + content + '\n', encoding='utf-8')
    print(f'{row["done"]} of {row["in_scope"]} items done; {row["backlog_open"]} backlog items open; '
          f'forecast {row["forecast"]}; pull requests from {prs_source}')


if __name__ == '__main__':
    main()
