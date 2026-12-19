<!-- SPDX-FileCopyrightText: 2026 Desk contributors -->
<!-- SPDX-License-Identifier: GPL-3.0-or-later -->

# The wiki

This directory is the source of the [GitHub wiki of Desk](https://github.com/brahm/desk/wiki), where the manuals of the apps live. The pages are written and reviewed here, like the code, and copied to the wiki. This README is not copied.

## Pages

Each page is a Markdown file named as its wiki page. The English pages and the Portuguese pages have names of their own, so that both live in one wiki:

| English | Portuguese | What |
|---|---|---|
| `Home.md` | `Inicio.md` | The first page, with the list of manuals |
| `Writer-Manual.md` | `Manual-do-Writer.md` | The manual of Desk Writer |
| `Tables-Manual.md` | `Manual-do-Tables.md` | The manual of Desk Tables, written with its first beta |
| `Slides-Manual.md` | `Manual-do-Slides.md` | The manual of Desk Slides, written with its first beta |

A link to another page names its file, `[the manual](Writer-Manual.md)`, so that it works in the repository too; the copy to the wiki drops the `.md`. `_Sidebar.md` and `_Footer.md` appear on every page. A new language adds its own pages, with names in that language, and a block of its own in the sidebar.

## Clips

`clips/LANGUAGE/APP/` holds the clips of the manuals, recorded from the running app by `ci/manual/record.sh`: an MP4 and a still of its first frame in WebP. A manual shows the still, which links to the clip. The website also shows some stills of Desk Writer as the screenshots of the app as it runs today.

The manual of Tables and the manual of Slides follow the plan of the manual of Writer: one chapter per part of the work, in the order of the user guide of the iWork '09 app, with a clip for each task that moves.
