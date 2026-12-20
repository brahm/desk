# iWork 16.0

> Pages, Numbers and Keynote 16.0 add one feature for everyone, the Keynote Interchange Format (`.keyx`). The rest of what is new needs the Apple Creator Studio subscription: the assistant, MCP for external AI agents and premium videos. Nothing of 15.4 was removed or moved to the subscription (D-045).

Tags: iwork, target, reference, mcp, keynote, numbers, pages
Updated: 2026-12-20

## What we know

- Apple keeps the user guide of each version online. The current one is
  at `https://support.apple.com/guide/pages/toc`, and an older one at
  `https://support.apple.com/guide/pages/toc/15.4/mac`, with `numbers`
  or `keynote` in the place of `pages`. A topic keeps its id from one
  version to the next, so two versions compare topic by topic. That is
  how 16.0 was reviewed on 2026-12-15: 190 topics of Pages, 174 of
  Numbers and 179 of Keynote, each against the same topic of 15.4.
- For everyone, 16.0 brings bug fixes and one feature. Keynote exports
  Keynote X (beta) in File > Export To and opens `.keyx` files. The
  format is JSON, made for agents and automation, and holds most of what
  a presentation has. Desk neither opens nor writes it (S200, D-047).
- For subscribers, each app gets three topics: Use intelligence
  features, Use the assistant, and Connect external agents. The
  assistant is a sidebar that writes and changes content from a request
  in plain language; it asks for macOS 27. In Numbers it also makes a
  table from a description and suggests charts, from the Table and Chart
  buttons of the toolbar. The Content Hub gets premium videos, which
  carry a watermark without the subscription. These are out of scope
  (W176, W177, T198, T199, S198, S199, D-004).
- MCP in iWork 16.0 is in Settings > General. Allow external assistants
  to connect is off at first. Copy URL gives the address an agent uses.
  Each agent asks for approval the first time, with Touch ID or the
  password. Show Connections lists the agents, each with Disconnect. An
  agent has the open documents, and the user undoes its changes like
  their own. Desk does the same with no subscription (D-046; W175, T197,
  S197).
- No topic left the guides and no feature that was free gained the mark
  of the subscription. The guide of formulas and functions is still the
  15.4 edition, so Numbers 16.0 has no new function.
- A few names changed. Send Copy of the Share menu is now Send a Copy.
  Show Usage Status of the menu Intelligence Features is now Show Usage,
  with Reset Permissions beside it. The handles of Record Audio are
  orange in Pages and green in Numbers; they were blue. The guide of
  Pages now says the toolbar starts with the Sidebar button and the name
  of the document, where it said the View button and the Zoom menu.
- A guide tells only what Apple wrote down. A control that moved without
  a line in the guide shows only on the screen of the Mac, which has
  Pages and Numbers 16.0 (7052.0.68) since December 2026.
- The screen of Numbers 16.0 showed two changes that its guide does not
  tell. The library of shapes is in the Content Hub, which asks for an
  account and the network. The export to Numbers '09 says it will be
  discontinued in a later version.
- The guide of Numbers names no tool, resource, prompt or transport of
  its MCP server, and the section of the Settings shows to subscribers
  alone. A Mac with no subscription cannot tell what the server exposes,
  so the tools of the server of Desk come from its own command register
  (D-061).
- The screen of Keynote 16.0 (7052.0.68, read on 17 December) showed
  the same two changes: the library of shapes left the Shape button for
  the Content Hub, and the export to Keynote '09 says it will be
  discontinued. The guide of Keynote names no tool of its MCP server
  either. Of the 179 topics of its guide, three are new against
  15.4, and all three are of the subscription.
- Keynote 16.0 lists 42 transitions, 43 build ins, 42 build outs and 10
  actions, where Keynote '09 had 27, 28, 27 and 4 in its standard set.
  Eleven transitions that Keynote '09 called obsolete are in the list
  again. [`corpus/keynote-survey.tsv`](../../corpus/keynote-survey.tsv)
  has one row for each effect, with its options, and for each menu
  item, control and shortcut of Keynote. Keynote was read in Portuguese,
  and 28 rows mark the English name of an effect as not confirmed.
- Desk Slides opens no file yet. Its Document pane and its Preferences
  are those of Desk Writer, and its command search lists commands of a
  text document (B-152, B-153).
- Numbers 16.0 has 355 functions. Six of them read prices from an online
  service and are out of scope (T106).
  [`corpus/numbers-survey.tsv`](../../corpus/numbers-survey.tsv) has one
  row for each, and for each menu item, control and shortcut of Numbers.
- In Numbers 16.0, Drop Cap shows for the text of a shape and not for a
  text box that grows with its text. A sound joins no group. Paste and
  Preserve Style is the Option form of Paste and Match Style, and it
  gave the same result as that command in seven cases, so Desk has one
  command for the two (D-055).
- Numbers shows some commands only when the system has a language of
  their kind. With Japanese: Vertical Text, Rotate to Horizontal, Full
  Width Characters. With Hebrew: the direction of a sheet, of a table
  and of a text. Vertical Text, the two items of Edit > Transformations
  and the Reverse Sheet Direction button of the sheet pane show as soon
  as the language is added. The three menu items of direction, Table
  Direction in the Table tab and the direction button of the Text tab
  show when Numbers is reopened. The list of the menus that
  the accessibility of macOS gives has these items even when they are
  hidden, so it does not tell whether they show: the open menu does.
- On the Mac a click with Option held, or Option and Return on the item
  under the pointer, chooses the Option form of a menu item. File >
  Duplicate, which then gives Save As, is a safe way to check it.
- A reading on the Mac that needs a movie or a sound uses the test media
  that the survey made, never a file of the maker. In the background
  the Mac refuses the menu items that touch the clipboard, and a
  context menu or a file panel needs the whole screen.
- The first time Pages or Keynote 16.0 opens on the Mac, it shows What's
  New with one button, Continue, which agrees to the licence of the app.
  Only the maker presses it: accepting terms is theirs.
- The state of a menu item, on or off, shows only in the open menu, so a
  reading of menu states needs the whole screen. Help > Keyboard
  Shortcuts opens the Tips app, not a window of Pages; the keys come from
  the guide of 16.0 instead (D-062).
- On 20 December 2026 the menus of Keynote were read for seven kinds of
  selection, the slide layouts made and deleted, and images dragged to
  the navigator; in Pages, Mail Merge and Create Style, the guides of a
  page template and Reapply Page Template (PS-3264 to PS-3273, KS-1400
  to KS-1409). Captures and notes stay on the Mac, in
  ~/Documents/readings-2026-12-20.

## Why it matters

A new release of iWork is a review of the inventory (D-045). This note
says how the review of 16.0 was made and what it found, so that the next
one starts from the same comparison and not from memory.

## Related

- [glossary](glossary.md): the target and the two machines.
