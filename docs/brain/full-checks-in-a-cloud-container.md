# Full checks in a cloud container

> The cloud threads run Ubuntu 24.04, whose GTK is too old for Desk. `ci/setup-env.sh` builds an Ubuntu 26.10 tree with GTK 4.24 and Libadwaita 1.10, and `scripts/check-all.sh` runs whole inside it, which the review gate needs before a pull request that changes code.

Tags: ci, gtk, checks, cloud, review-gate
Updated: 2026-12-18

## What we know

- The review gate refuses a pull request of code after a partial run
  (`KIT_ONLY=1`). The whole run needs GTK 4.24 and Libadwaita 1.10.
- `ci/setup-env.sh` makes that tree with debootstrap (release
  `stonking`, 26.10) and the packages the CI installs. The archive of
  Ubuntu is reachable from the cloud container.
- Inside the tree: bind the repository, `~/.cargo` and `~/.rustup`, run
  under `xvfb-run`. Keep a target folder of its own and bind it on
  `target/` in a private mount namespace (`unshare -m`), since the UI
  tests call `target/debug/...`.
- The validation of ODF needs Java 21 (`openjdk-21-jre-headless`) for
  `jing`. It also needs the schemas from Maven, which answered 429 to
  repeated downloads. Fetch them once into `target/odf-schema/1.3`.
  curl in the tree needs the CA bundle of the proxy at its usual path.
- The fuzz step rewrites `fuzz/Cargo.lock` when it lags behind the
  crates; commit it, or the fingerprint of the change moves.
- A whole run took about 25 minutes, most of it the UI tests.

## Sources

- Phase SA, pull request 461 (18 December 2026).
