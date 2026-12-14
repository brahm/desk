---
name: update-from-template
description: Use when the maker asks to update the kit or says the template changed, or when a lesson of this project is worth taking to the template. Brings the template's newer rules, skills and scripts into the project without losing what was fitted to it, and takes the project's proposed lessons the other way.
---

# Keep the project and the template in step

`docs/kit.md` names the template this project was made from, the version
of the kit it has, and the files that come from the kit.

The kit was this project's starting point, and the project grows from
there. Taking a newer version is the maker's choice: the project needs
none to keep working, so bring one in only when the maker asks.

## Bringing the template's changes in

1. Get the template: `git clone --filter=blob:none` of the address in
   `docs/kit.md` into a temporary folder, or the local copy the maker
   points to. The update needs its history, not a shallow clone. If it
   cannot be reached, say so in one line and stop.
2. Read its `HISTORY.md` from this project's kit version onwards. If
   there is nothing newer, say so in one line and stop. A project of 1.x
   (no `docs/kit.toml`) goes to 2.0 by
   `python3 KIT/tools/migrate-1x.py .`, KIT being the copy of step 1,
   instead of step 3: it does that step and the records, and lists what
   it could not settle.
3. Merge it in: `python3 scripts/update-kit.py TEMPLATE_FOLDER`. It
   fills the template of this project's kit version and the new one with
   the values of `docs/kit.toml`, and merges the kit's change into each
   file of the kit, keeping what the project fitted
   ([kit.md](../../../docs/kit.md#the-files-that-come-from-the-kit)).
   Resolve each conflict it lists: keep what is right of both sides and
   remove the markers. Read `git diff`, and judge each file it lists as
   left out, or as no longer in the template, by the template's
   `HISTORY.md`. A new rule that conflicts with a decision of the
   project is a question for the maker.
4. Check and record: run `scripts/check-all.sh` (the kit version in
   `docs/kit.md` came with the merge). Title the pull request `Update the
   agent kit to version X`: it becomes the HISTORY line. If `HISTORY.md`
   or the project log has no `records` markers, add them where the
   template has them, as `<!-- records: begin, after SHA -->` with the
   last commit of main, so that the history written by hand stays.
   Report what came in, and what you left out and why.

## Taking lessons to the template

1. List the rows of `docs/lessons.md` with the status `proposed`.
2. Write each one as it would read in the template: the change to
   the rule, the skill or the check, in general words, without this
   project's names or subject.
3. Send it. With write access to the template's repository, open one
   pull request there with the changes, a line in its `HISTORY.md`, and
   its tests run. Without it, give the maker the text to apply. A pull
   request to another repository is opened only when the maker asked for
   it or agreed to it.
4. Mark the rows `in template` with the pull request once it is
   merged.
