# Writing style

How documentation, comments, commit messages, history lines, pull
requests and reports to the maker are written in Desk. The aim
is text that a person reads once and understands, and that is still true a
month later.

`python3 scripts/check-prose.py` checks the Markdown a change touches:
the signs on the lines it touches, the measures on each whole page.
`--stdin NAME` checks a pull request or a commit message. Each problem
it prints points to a section of this page. The skill `fix-prose` shows how
to rewrite each one. A failure blocks the change; a warning asks for a
second look. Where a text truly needs the form the check refuses, a line
`<!-- prose: ok: REASON -->` before it says why. The review reads every
such line, and the dashboard counts them.

## Words

- Plain words. Use the word of the domain (an invoice, a build, a
  paragraph) and the short word a newcomer knows: `use`, not `utilize`;
  `do`, not `perform`; `usar`, not `utilizar`; `fazer`, not `realizar`.
- No stock words of AI text (`delve`, `tapestry`, `pivotal`, `seamless`,
  `leverage`, `showcase`, `underscore`) and no sales words (`powerful`,
  `cutting-edge`, `effortless`, `revolutionary`, `poderoso`, `incrível`).
- No inflated claims (`a testament to`, `marks a pivotal moment`,
  `plays a crucial role`, `um testemunho de`, `marca um momento`) and no filler
  (`it is worth noting that`, `vale ressaltar`). Say the fact.
- The terms of [the glossary](brain/glossary.md), and never the words it
  forbids.

## Voice

- Active and concrete. "The script stops when the phase has open rows",
  not "Execution may be halted in certain circumstances".
- The reason, not only the fact. A decision, a rule or a comment says
  why. The what is usually visible already.
- Say a thing directly. No "not X, but Y" built for effect, no clause
  hung on the end of a sentence (`, highlighting…`, `, ensuring…`,
  `, destacando…`), no chat leftovers (`I hope this helps`,
  `great question`).
- Honest and neutral. Say what was not done, what failed and what is a
  guess. Use a person's name or "they" unless their pronouns are known.
- Write for the reader who will act on the text. Do not borrow authority
  ("experts agree") or inflate importance; these two the check cannot
  see, so the review reads for them.

## Form

- Lead with the result or the ask.
- A list is for things that are really parallel; an argument is prose.
- No bold as a label at the start of an item or a paragraph, and little
  bold anywhere else. A heading or a table does that work.
- No dash as a connector and no arrow chain (`A → B → C`). A dash between
  clauses becomes a comma, a colon, a period or parentheses. Write a range
  as "20 to 40".
- Headings in sentence case, short, saying what the section holds.
- Absolute dates (2026-11-16), and dated numbers. Cite ids where they
  explain something: `F-104`, `D-003`, `B-007`, `#42`.
- Link instead of repeating.

## Plain language

The check measures each text of 80 words or more. Past the first limit it
warns; past the second it fails.

| Measure | First limit | Second limit |
| --- | --- | --- |
| Sentences in the passive voice | 25% | 40% |
| Words that are adverbs in -ly or -mente | 2% | 4% |
| Words that are nouns in -tion or -ção | 4% | 7% |
| Sentences of more than 25 words | 15% | 30% |
| Numbered steps with a sentence of more than 20 words | 30% | 60% |

The evaluation set these limits. On Sonnet, in both profiles, the guides
of its writing task stayed under 7% passive and 5% long sentences, and the
kit's own pages under 30% long. So the limits leave room for a careful
page and stop a careless one.

A numbered step is one action, in the imperative, in the active voice, in
20 words or fewer. Put the detail in a sentence after it.

## Rhythm

- Vary the length of sentences within a paragraph. The check warns when
  most paragraphs have sentences of the same length.
- Do not cut one sentence into a list of short items. Write the sentence.
- Never add a short sentence only for effect ("And it works.").

## By kind of text

| Text | Form |
| --- | --- |
| Code comment | By [CONTRIBUTING.md](../CONTRIBUTING.md#comments): a short header per file, a short contract per public item, inside a body only the why. |
| Commit message | Imperative subject of at most 72 characters, then what changed and why. |
| Pull request | What it does, the rows it covers, how it was tested, and what it left undone and where it went. It holds the HISTORY line and the project log entry as they are written. |
| HISTORY line | `Added:`, `Changed:`, `Fixed:` or `Removed:`, one change in plain words for a visitor, with the pull request. |
| Project log | A dated entry: what was done, each decision with its reason, what followed, what was left undone. |
| Specification | The goal in the maker's words, numbered acceptance criteria a test can check, what is out, what was assumed, and the questions for the maker. |
| Report to the maker | The outcome first, then what it depends on, the decisions assumed, what was left undone and where it went, and at most one next step. In pt-BR. |
