---
name: build-prototype
description: Use to propose a prototype, with its estimate of time and tokens, and build it on the owner's yes; the one skill that asks before it runs - at the end of start-project when the project has a screen or rules of state the owner has not seen yet, in specify-work when the open question is how something should look or behave and neither the owner's words nor a reference settle it, and whenever the owner asks to see it before it is built. Builds a throwaway prototype that answers one question of design with something to click, records the verdict as a decision, and keeps it out of main.
---

<!-- Adapted from the prototype skill of mattpocock/skills by Matt Pocock
     (https://github.com/mattpocock/skills), MIT licence (LICENSE.txt). The kit proposes
     it at moments of its process and records the verdict as a decision. -->

# Answer a question of design with a throwaway prototype

A prototype is throwaway code that answers one question. It is the one
skill of the kit that **asks before it runs**. When the moment comes, ask
the owner once, in one message:

- the question it answers, and its shape (step 1);
- **the estimate**, as ranges of agent time and of tokens, for the
  prototype and for building the item for real: from past sessions of a
  similar size in `docs/dashboard/sessions.tsv` (`agent_minutes`,
  `tokens`) when there are some, otherwise from the size of the work (a
  set of UI variants costs about three times a logic prototype). Say what
  the estimate rests on, and that it is not a measure;
- what you recommend: the prototype when a wrong guess would cost more to
  redo than the prototype costs, the full development otherwise.

Keep working on what does not depend on the answer. On a yes, build it;
on a no, record it with `record-decision` and go on with the full
development. When the owner asked for it, that is the yes. Ask at most
once per question, and propose none when the reference or a decision
already answers it, or the change follows a screen or a rule the owner
has seen. When the owner chose otherwise (a
decision, or the owner's defaults: build without asking, or none),
follow that choice.

1. **Name the question** in one sentence, in the owner's words, and pick
   the shape that answers it:
   - "Do these rules feel right?" (states, steps, what is allowed when):
     one HTML file the owner opens with a double click, by
     [LOGIC.md](LOGIC.md).
   - "What should this look like?": three variants (five when the owner
     asks) that differ in structure, not colour, switched by a bar at the
     bottom, by [UI.md](UI.md). In a project with no screens yet, all variants live
     in one HTML file with fixed sample data; in a project with screens,
     on the page that will host them.
   If the question is unclear and the owner is away, take the shape that
   matches the code around it and write the assumption at the top.
2. **Keep it throwaway and visible as such.** Its name holds `prototype`,
   it runs with one command or a double click, it keeps its state in
   memory, it has no tests and no polish, and it shows the whole state
   after every action. It never reaches real data, real accounts or a
   paid service.
3. **Work on a branch** `prototype/NAME`, never on `main`. It is not a
   set of tasks: it gets no inventory row, no review and no pull request.
4. **Hand it over** with how to open it and what to look at. The useful
   answers are "that should not be possible" and "the header of B with the
   list of C": change the prototype until the owner can decide.
5. **Record the verdict** with `record-decision`: the question, the answer,
   and the branch that holds the prototype. Fold what was validated into
   the real work (the inventory rows, the specification of the item);
   the logic module of a logic prototype can be lifted into the code, but
   a screen is rewritten properly. Delete nothing on the branch: it is the
   source of the decision.
6. **Report** with `report-to-owner`: the question, the verdict and what
   changed in the plan.
