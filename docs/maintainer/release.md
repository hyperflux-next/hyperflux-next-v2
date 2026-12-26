# Releasing

1. On `dev`, run `scripts/set-version X.Y.Z`. It changes the files that
   name the version and adds entries to the Debian and RPM changelogs.
   Write the `## X.Y.Z` section of `CHANGELOG.md`. It becomes the
   release notes, which means it has to cover every distribution. End it
   with the fingerprints of the project signing key: the install guides
   send people there to check the key they downloaded. Run
   `python3 -m pytest tests` and open a pull request.
2. Once CI is green, merge `dev` into `main` with a merge commit, never a
   squash. That keeps `dev`'s commits in `main`'s history, and the next
   merge brings nothing but what's new.
3. Tag the merge commit on `main` with a signed tag and push it:
   `git tag -s vX.Y.Z -m "HyperFlux Next V2 X.Y.Z"`, `git push origin vX.Y.Z`.
4. The tag starts `release.yml`. It builds and install-tests all the
   packages from the tag and assembles the unsigned repository, with the
   previous release carried over from the live site. That release's packages
   are signed again with the new ones, so the workflow runs
   `scripts/repo-verify.sh` on the live site first and stops if it can't
   fetch it. Then it opens a draft release with the changelog section.
   Download the site:
   `gh run download RUN_ID --name site-unsigned --dir site`.
5. Sign it, then check it with nothing but the public key, as
   [signing](signing.md) describes:
   `scripts/repo-sign.sh site`, then `scripts/repo-verify.sh site`.
6. Try it on hardware before anyone else gets it. Serve the site locally
   (`python3 -m http.server -d site 8000`) and point a test system's
   repository entry at `http://localhost:8000/arch` (or the other
   distribution's directory). Update, reboot, and run
   `hyperfluxctl doctor`, `status` and the apps.
7. `scripts/repo-publish.sh site` shows the gh-pages commit it would make.
   `scripts/repo-publish.sh site --push` signs `SHA256SUMS`, checks that the
   draft release is there, pushes the commit and uploads the signed packages
   to the draft.
8. Check the draft's assets and notes, then publish it on GitHub.

When the distributions' `openrazer-daemon` moves to a new OpenRazer
release, the weekly workflow fails its install tests. Update the OpenRazer
pin and the patch, and the versions the driver package provides, then
release a new version. On Debian and Ubuntu the provided version is
`OPENRAZER_DEBIAN_DAEMON` in the pin, their daemon's own, since it accepts
no other. A release whose daemon differs in nothing but its
version string (3.12.5 was one) can go on the `daemons` list in
`scripts/install-test.sh` instead, while the distributions disagree.

`packaging/releases` lists the distribution releases the site serves.
Every week, `scripts/releases.py check` asks the distributions what is
current and what's coming. It counts a Fedora release from the day it
branches, an Ubuntu one from about six weeks before its release date, and
Debian's testing release. The same run builds and install-tests each
missing release, plus Fedora Rawhide, the Ubuntu in development and
Debian unstable. A new release is known to work before it goes on the
list. Keep a distribution's releases in order, oldest first: the site's
`hyperflux-next.sources`, which older guides name, is a copy of the first
one's file.

When the list needs a change, the weekly workflow opens a pull request
against `dev`, "Distribution releases to add or drop". It holds what
`scripts/releases.py apply` changed: the list's lines and, for a new
release, a `packaging/containers/BUILD.Containerfile`. That one is copied
from its distribution's newest, with the new image pinned by digest.
Dependabot keeps the digest current. The docs are yours.
`tests/test_docs.py` and `tests/test_packaging.py` fail until they name the
right releases and their `.sources` files. Fix them on the branch and
merge. Then release as above.

The pull request needs a token of its own. One made with the workflow's
own token starts no checks. Make a fine-grained personal access token for
this repository only, with read and write access to contents and pull
requests. Save it as the repository secret `RELEASES_TOKEN`. Without it,
the workflow opens an issue with the same title. Then run
`scripts/releases.py apply` yourself.

Dependabot opens its updates against `dev` on Mondays: the GitHub Actions,
the crates and the build images, one pull request each. An update within
the same major version merges itself once every check `dev` requires has
passed (`.github/workflows/dependabot-merge.yml`). A new digest for the
same image and tag does too. A major one waits for review. They
reach `main` with the next release. The automatic merge needs `dev` to
require those checks, which a free plan allows for a public repository
but not a private one.
