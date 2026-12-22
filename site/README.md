# Website

The project website, published on GitHub Pages at
<https://brahm.github.io/desk/>. It has one page for the suite, one page
for each app, the roadmap and the decisions that shape Desk, in English
at the root and in Brazilian Portuguese under `pt-BR/`. The maker chose
its look on 19 December 2026 (direction A, D-077): the suite page and the
app pages follow the visual language of the pages of GNOME apps, with
Desk's own words, icons and colours, and say that Desk is an independent
project.

## How it is made

[build.py](build.py) writes the pages. The words come from
[text/en.toml](text/en.toml) and [text/pt-BR.toml](text/pt-BR.toml),
which have the same keys; the figures come from the records, through the
functions of [scripts/dashboard.py](../scripts/dashboard.py), so that a
page says what `main` says on the day it is built:

- the features done, from the inventory, in total and per app;
- the state of each stage, from `docs/dashboard/phases.tsv`;
- the forecast of parity and the days left per stage, from the roadmap;
- the number of decisions, from `docs/decisions.md`.

The text of a stage names the phases it groups, so a phase added to the
roadmap needs a line in `[phases]` and a place in `[[roadmap.stages]]`,
in both files; `build.py` stops if a section of the English file is missing from another.

The screenshots of an app page are of two kinds, and each carries a label
that says which:

- an approved proposal, from [docs/mockups](../docs/mockups), the
  window Desk will have (D-064). Those of another language are in a folder
  of `docs/mockups` named by its tag, such as `docs/mockups/pt-BR`, and
  only the ones a page shows are there;
- the app as it runs today, a still of a clip of the manual, from
  `docs/wiki/clips/`, in the language of the page.

[style.css](style.css) is the whole style, light and dark, and
[site.js](site.js) moves the carousel of screenshots; without it the
carousel still scrolls. [img/pattern.svg](img/pattern.svg) is the
pattern of the app banners, drawn for this site.

`ci/build-site.sh` assembles the site in `target/site`: it runs
`build.py`, copies the style, the script, the logo and the app icons from
[data](../data), so that they have one source, and generates the progress
dashboard. Open `target/site/index.html` in a browser to see it. The
[Website workflow](../.github/workflows/pages.yml) builds it on every
pull request that touches it and publishes it from `main`.

## Progress dashboard

`painel/index.html` is not in this directory: `ci/build-site.sh` generates
it with `scripts/dashboard.py` from the inventory, the roadmap and the backlog,
so the published page is rebuilt whenever one of them changes on `main`.
It is in Portuguese, and has a script that filters the list of
features. See [docs/dashboard](../docs/dashboard/README.md).

## The manuals

The manuals live in the GitHub wiki, written in
[docs/wiki](../docs/wiki/README.md) with their clips. The old address of
the manual of Desk Writer on this site, `manual/writer/`, now sends the
reader to it. The Wiki workflow copies `docs/wiki` to the wiki on each
push to `main` that changes it.

## Translations

English is at the root, and each translation is a directory named by its
language code, as GNOME names its translations. To add a language, copy
`text/en.toml` to `text/CODE.toml`, translate it, and add the code to
`LANGS` in `build.py`. The pages of a translation are content for users
and fall under the exception of decision D-018, which keeps the
repository in English but keeps the Portuguese translation of the apps
and of the site.

## Sharing the site with the Flatpak repository

The Flatpak repository of Desk is published on the same GitHub Pages
site, so the two share one address and one deployment. The pages must
not use these paths, and `ci/build-site.sh` fails if they do:

| Path | Content |
|---|---|
| `/repo/` | The OSTree repository, signed with GPG, with the nightly, beta and stable branches |
| `/desk.flatpakrepo` | The file that adds the repository: `flatpak remote-add --if-not-exists desk https://brahm.github.io/desk/desk.flatpakrepo` |
| `/*.flatpakref` | One file per app, to install it with one click |
| `/flatpak/` | Reserved for anything else the repository needs, such as the public key |

GitHub Pages replaces the whole site on each deployment, so the
repository cannot be uploaded on its own. The
[Flatpak workflow](../.github/workflows/flatpak.yml) keeps it between
runs as `flatpak-repo.tar`, an asset of the `flatpak-repo` release:
after each build from `main` or from a beta tag, it unpacks the last
copy, adds the build with `ci/flatpak-publish.sh`, uploads it again and
runs the Website workflow, which unpacks it into `_site` before the
upload step. Each branch keeps its last five builds, and the debug
symbols stay out, so that the site stays under the 1 GB that GitHub
Pages allows. After each deployment, the Website workflow installs the
app from `desk.flatpakrepo`, as people do.

The nightly branch is published every night. The beta branch is
published when a tag such as `v0.5.0-beta1` is pushed, or when the
Flatpak workflow is run by hand with the beta channel.

### The signing key

The repository is signed with a GPG key kept in the `FLATPAK_GPG_KEY`
secret of the GitHub repository, as an armored private key with no
passphrase. The workflow exports its public part into
`flatpak/desk.gpg` and into the `GPGKey` of the `.flatpakrepo` and
`.flatpakref` files. To create it, on a computer you trust:

```sh
export GNUPGHOME=$(mktemp -d)
gpg --batch --passphrase '' --quick-gen-key "Desk Flatpak repository" rsa4096 sign never
gpg --armor --export-secret-keys | gh secret set FLATPAK_GPG_KEY --repo brahm/desk
gpg --armor --export-secret-keys > desk-flatpak-key.asc   # keep it offline
rm -rf "$GNUPGHOME"
```

The key must not change once people have added the repository, since
Flatpak would refuse the updates signed with a new one. Keep the copy
offline, to put it back in the secret if it is lost.
