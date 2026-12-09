---
name: write-setup-wizard
description: Use by itself when the work reaches steps only the owner can take - creating an account, getting an API key or a token, setting a secret of the repository or of the CI, configuring a hosting dashboard or a domain, or running a one-off migration - and they are more than one or two clicks. Writes a script that walks the owner through them one at a time, opens each page, takes each value and writes it where it belongs, without the value ever passing through the conversation.
---

<!-- Adapted from the wizard skill of mattpocock/skills by Matt Pocock
     (https://github.com/mattpocock/skills), MIT licence (LICENSE.txt). The kit runs it at a
     moment of its process; template.sh beside this file is its library. -->

# Walk the owner through what only they can do

Never ask the owner to paste a secret into the conversation: a key read
by the agent is a key leaked. A wizard takes it in their terminal, hidden,
and writes it to `.env` (ignored by git) or to a secret of GitHub. Steps
you can take yourself are not in a wizard; one link and one click need
only a sentence in the report.

1. **Find every step and every value** from the repository before asking:
   `.env.example`, the README, the configuration of the framework, and
   each `secrets.*` or `vars.*` of `.github/workflows/`. For each value
   know where the owner gets it, where it is written (`.env`, a GitHub
   secret, both, or nowhere) and whether it is secret.
2. **Write each step as a stranger could follow it**: the page to open,
   what to click, where the value shows, which variable it fills. Where
   you do not know the current screen of a service, say so in the step
   instead of guessing. A step that costs money or cannot be undone gets a
   `confirm` and its consequence in one line.
3. **Write the script** from [template.sh](template.sh): copy it to
   `scripts/setup-NAME.sh` and replace the example stage with one `stage`
   per step, in order, with its helpers (`open_url`, `ask`, `ask_secret`
   for anything secret, `write_env`, `set_secret` only for what the CI
   needs, `confirm`). Keep the library above the marker as it is.
4. **Check it without running it**: `bash -n`, `shellcheck` when present,
   `chmod +x`; follow it by reading that each value lands where step 1
   said and that each secret name matches the workflows. Do not run it:
   it waits for a person.
5. **Hand it over** in one message, in the owner's language: the command
   to run in a terminal at the root of the project, what it will ask for,
   and how long it takes. A wizard that will be run again (a new machine,
   a new collaborator) is committed and linked from `CONTRIBUTING.md`;
   a one-off is deleted after it ran.
6. **Record** what the setup produced that the next session needs (which
   service, which variable names, never the values) with `update-brain`.
