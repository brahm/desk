---
name: interview-owner
description: Use when the brief of a new project is vague (start-project runs it at its step 2), when an item's goal or behaviour is too unclear to write its acceptance criteria (specify-work), or when the owner asks to be questioned about a plan or an idea. Interviews the owner in rounds of numbered questions, each with the answer you recommend, until nothing the plan needs is left to guess.
---

<!-- Adapted from the grilling skill of mattpocock/skills by Matt Pocock
     (https://github.com/mattpocock/skills), MIT licence (LICENSE.txt). The kit runs it at
     a moment of its process and limits it to what belongs to the owner. -->

# Interview the owner until the plan is clear

The owner may not be a programmer. Ask about the product and its use,
never about the technology: the how is yours (rule 3 of AGENTS.md).

1. **Find the facts yourself first.** What the repository, the brief, the
   brain (`python3 scripts/brain.py find WORDS`) or the reference can
   answer is never a question for the owner.
2. **Draw the tree of what must be decided.** Each decision opens the ones
   that hang on it: who uses it, what "done" means, what is in and out,
   what may never go wrong, what it must look or behave like. The
   **frontier** is every decision whose prerequisites are already settled.
3. **Ask the whole frontier in one round**, at most seven questions, in the
   owner's language, each numbered and with the answer you recommend:

   ```
   **Q1. <short title>**: <the question, in plain words, with the options when there are some>
   Recommended: <your answer, and why in one line>
   ```

   Word each question so that "yes" accepts your recommendation, and say
   that a "yes to all" is a valid answer. A question whose answer depends
   on another question of the same round waits for the next round.
4. **Recompute the frontier** after each answer and ask the next round.
   What the owner leaves open after you asked once is yours: settle it as
   `Current (assumed, not contested)` with `record-decision`.
5. **Stop when the frontier is empty**, or at once when the owner says
   to decide (the rest goes by step 4). Do not stretch the interview past
   what the plan needs: a short brief for a small project gets one round.
6. **Write it down as you go**: each answer that is a decision with
   `record-decision`, each word of the domain in `docs/brain/glossary.md`,
   and what is ruled out as an inventory row `Out: reason`. Then summarise
   what was settled in five lines or fewer and continue the skill that
   called you.
