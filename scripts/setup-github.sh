#!/usr/bin/env bash
# Turns on, for this project's GitHub repository, what the automatic review
# needs (docs/kit.md, "The automatic review"), so that nobody has to click
# through the settings:
#
#   1. the secret CLAUDE_CODE_OAUTH_TOKEN, the token of the maker's Claude
#      Pro or Max plan, made by `claude setup-token`;
#   2. two rulesets on the default branch: changes arrive by pull request,
#      the checks `Review`, those of checks.yml and those of project.yml
#      must pass, with no bypass, and a change to the files of
#      .github/CODEOWNERS waits for the maker;
#   3. a squash merge whose commit message is the title and the
#      description of the pull request (scripts/records.py).
#
# Usage: scripts/setup-github.sh [--repo owner/name] [--check NAME]...
#            [--only-checks] [--replace-token] [--no-token] [--no-rules]
#            [--dir DIR] [--yes] [--dry-run]
#
# Run it on your computer, at the root of the project, with the GitHub CLI
# (gh) signed in. It names the folder and the repository, and asks before
# it changes anything (--yes does not ask); it stops when the repository
# is not the one of docs/kit.toml, unless --repo names it. It can be run
# again at any time: a secret that exists is kept unless --replace-token
# is given, and the rulesets, named "agent-kit: main checks" (the required
# checks, which nobody bypasses) and "agent-kit: main" (a pull request and
# the Code Owner), are updated in place, keeping the checks they already
# require. Each --check adds a required
# check, such as the job of a CI the project had before the kit;
# --only-checks requires only those given and `Review`. --dir names the
# project when the script runs from elsewhere (the kit's install.sh does).
#
# The token is read from the variable CLAUDE_CODE_OAUTH_TOKEN, or typed at
# the terminal without being shown. It goes from memory to `gh secret set`
# through a pipe: never to a file, never on a command line.
#
# A personal account cannot approve its own pull request, so the ruleset
# asks for no approval count; the repository's admins (the maker) may merge
# a pull request that waits for a Code Owner with the bypass, knowing why.
# A bypass covers every rule of its ruleset, so the checks are in the other
# one, which has none: a red check stops the merge even for an admin.
# GitHub Free has no rulesets for private repositories: the script then
# says so, and the review still comments on every pull request.

set -euo pipefail

DIR=$(dirname "$0")/.. REPO= REPO_GIVEN=0 CHECKS= ONLY=0 YES=0 REPLACE=0 TOKEN_STEP=1 RULES_STEP=1 DRY=0
RULESET_NAME='agent-kit: main' CHECKS_RULESET='agent-kit: main checks'
while [ $# -gt 0 ]; do
    case "$1" in
        --repo) REPO=$2; REPO_GIVEN=1; shift 2 ;;
        --check) CHECKS=$CHECKS$2$'\n'; shift 2 ;;
        --only-checks) ONLY=1; shift ;;
        --yes) YES=1; shift ;;
        --replace-token) REPLACE=1; shift ;;
        --no-token) TOKEN_STEP=0; shift ;;
        --no-rules) RULES_STEP=0; shift ;;
        --dir) DIR=$2; shift 2 ;;
        --dry-run) DRY=1; shift ;;
        -h|--help) sed -n '2,38p' "$0"; exit 0 ;;
        *) echo "unknown option: $1" >&2; exit 2 ;;
    esac
done
cd "$DIR"

say() { printf '%s\n' "$*"; }
die() { printf 'setup-github.sh: %s\n' "$*" >&2; exit 1; }
interactive() { [ -t 0 ] && [ "$DRY" = 0 ]; }

command -v gh >/dev/null || die 'the GitHub CLI is not installed: https://cli.github.com (then run: gh auth login)'
if ! gh auth status >/dev/null 2>&1; then
    if interactive; then
        say 'The GitHub CLI is not signed in. Signing in now (gh auth login):'
        gh auth login
    else
        die 'the GitHub CLI is not signed in: run gh auth login'
    fi
fi

if [ -z "$REPO" ]; then
    REPO=$(gh repo view --json nameWithOwner -q .nameWithOwner 2>/dev/null) \
        || die 'no GitHub repository found here; give it with --repo owner/name'
fi
[[ "$REPO" =~ ^[A-Za-z0-9][A-Za-z0-9-]*/[A-Za-z0-9._-]+$ ]] || die "--repo \"$REPO\" is not owner/name"
# The project's own repository, as init-project.sh kept it: a folder of
# another repository (a parent, a clone beside it) is refused.
KIT_REPO=$(sed -nE 's/^repo = "(.*)"$/\1/p' docs/kit.toml 2>/dev/null | head -n 1 || true)
if [ -n "$KIT_REPO" ] && [ "$KIT_REPO" != "$REPO" ] && [ "$REPO_GIVEN" = 0 ]; then
    die "this folder ($PWD) is the project $KIT_REPO by docs/kit.toml, but gh finds $REPO here; run it at the root of the project, or give --repo $REPO if that is the one"
fi
say "Project folder: $PWD"
say "Repository: $REPO"
if [ "$YES" = 0 ] && interactive; then
    read -r -p "Set up the automatic review of $REPO? [Y/n]: " answer || answer=n
    [[ ! "$answer" =~ ^[nN] ]] || die 'nothing was changed'
fi

# The pull requests have the automatic review: a small change of code no
# longer needs a review on the computer first (docs/review.md).
ci_review_on() {
    local file=docs/review.toml
    [ -f "$file" ] && ! grep -qs '^ci_review = true' "$file" || return 0
    if [ "$DRY" = 1 ]; then say "would: set ci_review = true in $file"; return; fi
    python3 - "$file" <<'PY'
import re, sys
path = sys.argv[1]
text = open(path, encoding='utf-8').read()
text, n = re.subn(r'^ci_review\s*=.*$', 'ci_review = true', text, flags=re.M)
open(path, 'w', encoding='utf-8').write(text if n else text.rstrip('\n') + '\nci_review = true\n')
PY
    say "$file: ci_review = true (commit it)."
}

# 1. The token of the maker's Claude plan, as a secret of the repository.
token_step() {
    if gh secret list --repo "$REPO" 2>/dev/null | grep -q '^CLAUDE_CODE_OAUTH_TOKEN[[:space:]]' \
        && [ "$REPLACE" = 0 ]; then
        say 'Secret CLAUDE_CODE_OAUTH_TOKEN: already set, kept (--replace-token to replace it).'
        ci_review_on
        return
    fi
    local token=${CLAUDE_CODE_OAUTH_TOKEN:-}
    if [ -z "$token" ]; then
        if ! interactive; then
            say 'Secret CLAUDE_CODE_OAUTH_TOKEN: skipped (no terminal to type it; run this script again in one,'
            say '  or set the variable CLAUDE_CODE_OAUTH_TOKEN for it).'
            return
        fi
        say ''
        say 'The automatic review runs on your Claude Pro or Max plan. It needs the token'
        say 'that "claude setup-token" prints, after you sign in with that account.'
        if command -v claude >/dev/null; then
            local answer
            read -r -p 'Run "claude setup-token" now? [Y/n]: ' answer || answer=n   # Ctrl-D: no
            if [[ ! "$answer" =~ ^[nN] ]]; then
                claude setup-token || say '(claude setup-token did not finish; paste a token you already have, or leave empty)'
            fi
        else
            say 'Claude Code is not installed here: run "claude setup-token" where it is.'
        fi
        read -r -s -p 'Paste the token (it is not shown; empty to skip): ' token || token=
        say ''
    fi
    token=$(printf '%s' "$token" | tr -d '[:space:]')
    if [ -z "$token" ]; then
        say 'Secret CLAUDE_CODE_OAUTH_TOKEN: skipped, no token given.'
        return
    fi
    if [[ "$token" != sk-ant-oat* ]]; then
        say 'This does not look like a token of "claude setup-token" (they start with sk-ant-oat).'
        local answer=n
        if interactive; then read -r -p 'Save it anyway? [y/N]: ' answer || answer=n; fi
        [[ "$answer" =~ ^[yY] ]] || { say 'Secret CLAUDE_CODE_OAUTH_TOKEN: not saved.'; return; }
    fi
    if [ "$DRY" = 1 ]; then
        say 'would: save the secret CLAUDE_CODE_OAUTH_TOKEN'
        ci_review_on
        return
    fi
    printf '%s' "$token" | gh secret set CLAUDE_CODE_OAUTH_TOKEN --repo "$REPO" >/dev/null
    say 'Secret CLAUDE_CODE_OAUTH_TOKEN: saved. It lasts about a year; then run this script with --replace-token.'
    ci_review_on
}

# 2. The ruleset of the default branch.
rules_step() {
    # One name per line: a job's name may hold commas.
    local given=$CHECKS
    CHECKS=Review$'\n'
    if [ "$ONLY" = 0 ]; then
        # The job of the template's checks.yml, when the project still has it.
        local rules_job='Backlog, dashboard, pages, records and licences'
        if grep -qsF "name: $rules_job" .github/workflows/checks.yml .github/workflows/kit-checks.yml; then
            CHECKS=$CHECKS$rules_job$'\n'
        fi
        # The jobs of project.yml, the checks of the project's language: a job's name, or its id.
        if [ -f .github/workflows/project.yml ]; then
            CHECKS=$CHECKS$(python3 - .github/workflows/project.yml <<'PY'
import re, sys
text = open(sys.argv[1], encoding='utf-8').read()
jobs = text.split('\njobs:\n', 1)[1] if '\njobs:\n' in text else ''
for m in re.finditer(r'^  ([\w-]+):[ \t]*\n((?:    .*\n|[ \t]*\n)*)', jobs + '\n', re.M):
    name = re.search(r'^    name:[ \t]*(.+?)[ \t]*(?:#.*)?$', m.group(2), re.M)
    name = name.group(1).strip('\'"') if name else m.group(1)
    # GitHub names the check of a matrix or of a called workflow otherwise: requiring
    # this name would hold every pull request. The maker names it with --check.
    if '${{' in name or re.search(r'^    (strategy|uses):', m.group(2), re.M):
        print(f'Not required: the job "{name}" of project.yml (a matrix, an expression or a called '
              'workflow); give the name GitHub shows for its check with --check.', file=sys.stderr)
        continue
    print(name)
PY
)$'\n'
        fi
    fi
    CHECKS=$CHECKS$given
    [ -f .github/CODEOWNERS ] || say 'Note: there is no .github/CODEOWNERS here, so no file waits for the maker (docs/kit.md).'
    # Two rulesets, since a bypass covers every rule of its ruleset: "agent-kit: main" asks
    # for a pull request and the Code Owner, which the maker may bypass; "agent-kit: main
    # checks" requires the checks, and nobody bypasses it, an agent with the maker's token
    # included.
    local id checks_id action=created
    id=$(ruleset_id "$RULESET_NAME")
    checks_id=$(ruleset_id "$CHECKS_RULESET")
    [ -z "$checks_id" ] || action=updated
    # The checks either ruleset already requires stay (before 2.0.9 they were in the first),
    # unless --only-checks.
    if [ "$ONLY" = 0 ]; then
        local r
        for r in $id $checks_id; do
            CHECKS=$CHECKS$(gh api "repos/$REPO/rulesets/$r" 2>/dev/null | python3 -c '
import json, sys
try:
    rules = json.load(sys.stdin).get("rules", [])
except ValueError:
    rules = []
for r in rules:
    if r.get("type") == "required_status_checks":
        for c in r.get("parameters", {}).get("required_status_checks", []):
            print(c.get("context", ""))
' || true)$'\n'
        done
    fi
    CHECKS=$(printf '%s' "$CHECKS" | awk 'NF && !seen[$0]++')$'\n'
    if [ "$DRY" = 1 ]; then
        say "would: save ($action) the ruleset \"$CHECKS_RULESET\" requiring: ${CHECKS//$'\n'/; }"
        say "would: save the ruleset \"$RULESET_NAME\": a pull request, and the Code Owner for .github/"
        return
    fi
    # The checks first, so that main is never without them.
    save_ruleset "$checks_id" "$(CHECKS=$CHECKS NAME=$CHECKS_RULESET ruleset_body checks)" || return 0
    save_ruleset "$id" "$(NAME=$RULESET_NAME ruleset_body review)" || return 0
    say "Rulesets \"$CHECKS_RULESET\" and \"$RULESET_NAME\": $action. Changes to the default branch need a pull"
    say "  request whose checks pass (${CHECKS//$'\n'/; }), with no bypass; a change to the files of"
    say '  CODEOWNERS waits for the maker, who may merge it with the bypass.'
}
ruleset_id() {
    gh api "repos/$REPO/rulesets?includes_parents=false" --jq ".[] | select(.name == \"$1\") | .id" 2>/dev/null \
        | head -n 1 || true
}
# The JSON of one ruleset: `checks` (the required checks, the branch kept, no bypass) or `review`
# (a pull request, the Code Owner, the admins' bypass through a pull request).
ruleset_body() {
    KIND=$1 python3 - <<'PY'
import json, os
base = {'name': os.environ['NAME'], 'target': 'branch', 'enforcement': 'active',
        'conditions': {'ref_name': {'include': ['~DEFAULT_BRANCH'], 'exclude': []}}}
if os.environ['KIND'] == 'checks':
    checks = [c.strip() for c in os.environ['CHECKS'].splitlines() if c.strip()]
    base |= {'bypass_actors': [], 'rules': [
        {'type': 'deletion'},
        {'type': 'non_fast_forward'},
        {'type': 'required_status_checks', 'parameters': {
            'strict_required_status_checks_policy': False,
            'required_status_checks': [{'context': c} for c in checks]}}]}
else:
    base |= {
        # The repository's admins (the maker) may merge a pull request that
        # waits for them, through the pull request only: never a direct push.
        'bypass_actors': [{'actor_id': 5, 'actor_type': 'RepositoryRole', 'bypass_mode': 'pull_request'}],
        'rules': [{'type': 'pull_request', 'parameters': {
            'required_approving_review_count': 0,   # a personal account cannot approve its own
            'require_code_owner_review': True,       # .github/ and the review's judge wait for the maker
            'dismiss_stale_reviews_on_push': False,
            'require_last_push_approval': False,
            'required_review_thread_resolution': False}}]}
print(json.dumps(base))
PY
}
# Creates the ruleset, or updates the one of that id; fails, having said why, when GitHub refuses.
save_ruleset() {
    local out
    if [ -n "$1" ]; then
        out=$(printf '%s' "$2" | gh api -X PUT "repos/$REPO/rulesets/$1" --input - 2>&1 >/dev/null) || { rules_failed "$out"; return 1; }
    else
        out=$(printf '%s' "$2" | gh api -X POST "repos/$REPO/rulesets" --input - 2>&1 >/dev/null) || { rules_failed "$out"; return 1; }
    fi
}
rules_failed() {
    RULES_FAILED=1
    if grep -qiE 'upgrade to github pro|make this repository public' <<<"$1"; then
        say 'Ruleset: not available. GitHub Free has no rules for private repositories.'
        say '  The review still runs and comments on every pull request, but cannot stop a merge.'
        say '  To have it stop one, make the repository public or move to GitHub Pro, and run this script again.'
    else
        say "Ruleset: GitHub refused it: $1"
        say '  Set it by hand as docs/kit.md, "The automatic review", says, or run this script again.'
    fi
}

# 3. A squash merge takes the title and the description of the pull
# request as its commit message: HISTORY.md and the project log are built
# from those messages (scripts/records.py).
merge_step() {
    if [ "$DRY" = 1 ]; then say 'would: make a squash merge take the title and the description of the pull request'; return; fi
    if gh api -X PATCH "repos/$REPO" -f squash_merge_commit_title=PR_TITLE \
        -f squash_merge_commit_message=PR_BODY >/dev/null 2>&1; then
        say 'Squash merge: its commit message is the title and the description of the pull request.'
    else
        say 'Squash merge: not set. In Settings, General, Pull Requests, set "Default commit message" to'
        say '  "Pull request title and description" (scripts/records.py builds the history from it).'
    fi
}

[ "$TOKEN_STEP" = 0 ] || token_step
[ "$RULES_STEP" = 0 ] || { rules_step; merge_step; }
say 'Done.'
