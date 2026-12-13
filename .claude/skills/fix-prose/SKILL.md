---
name: fix-prose
description: Use by itself before prose you wrote is committed or sent (a page, a HISTORY line, a commit message, a pull request, a report), and whenever scripts/check-prose.py fails or warns. Shows how to rewrite each problem the check names, by the section of docs/writing-style.md it points to.
---

# Fix the prose

Run `python3 scripts/check-prose.py` on the pages you changed. For a pull
request or a commit message, pipe its text to
`python3 scripts/check-prose.py --stdin NAME`. Each line names a rule and
a section of [docs/writing-style.md](../../../docs/writing-style.md).
Rewrite until nothing fails, then read each warning and fix the ones that
hold. Keep what the text says: change the form, never the facts.

## Words

<!-- prose: ok: the column "Before" quotes the signs it shows -->
| Before | After |
| --- | --- |
| This powerful tool seamlessly delves into your logs. | The tool reads your logs. |
| The release marks a pivotal moment for the project. | The release adds export to PDF. |
| It is worth noting that the cache expires after one hour. | The cache expires after one hour. |
| Utilize the script to perform the migration. | Use the script to migrate. |
| O módulo realiza a validação dos dados de forma eficiente. | O módulo valida os dados. |
| The owner approves the merge. (the glossary forbids `owner`) | The maker approves the merge. |

## Voice

<!-- prose: ok: the column "Before" quotes the signs it shows -->
| Before | After |
| --- | --- |
| The tests were run and no failures were found. | The tests pass. |
| The parser now accepts dates, highlighting our focus on quality. | The parser now accepts dates. |
| It's not a bug, it's a missing rule. | The behaviour follows no rule; the rule is missing. |
| I hope this helps! Let me know if you need anything else. | (delete it) |

## Form

<!-- prose: ok: the column "Before" quotes the signs it shows -->
| Before | After |
| --- | --- |
| `- **Speed:** the page loads in 2 s.` | `- The page loads in 2 seconds.` or a table with a column "Speed" |
| The check fails — the row has no phase. | The check fails because the row has no phase. |
| Install → configure → run. | Install it, configure it, then run it. |
| This is **really** important. | Say why it matters, without bold. |

## Plain language and rhythm

- A sentence over 25 words: split it where a new subject starts, or turn
  a list inside it into a table.
- A passive sentence: name who does it. "The file is read by the hook"
  becomes "The hook reads the file".
- A step over 20 words: keep one action in the imperative, and move the
  detail to a sentence after it.
- Paragraphs whose sentences have the same length: join two short ones,
  or split a long one, where the meaning allows.
- One sentence cut into a list of short items: write the sentence.
- A short sentence only for effect ("And it works."): delete it.

## When the form is needed

A quoted error message, a name you do not choose, or a list of the signs
themselves may need what the check refuses. Put the words in inline code,
or add `<!-- prose: ok: REASON -->` before the paragraph. The review reads
the reason; an exception without one fails.
