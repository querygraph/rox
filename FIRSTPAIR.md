# The Rox Guide on First Pair

slug: rox
shelf: programming, querygraph
default_edition: full

## Ownership

Rox owns [the guide](GUIDE.md), [its programs](examples/guide/), [the cover and headboard](cover/), [the manifest](book.build.json) and [the typesetting](docs/book/). The images should match those in `~/icloud/art`. First Pair owns the builder, the catalog, the readers and the uploads. Read `~/src/firstpair/AGENTS.md` before you publish.

## Build

### Private four-language edition

Keep the published files in `docs/book/dist` untouched. For the private
EPUB use the same builder with a temporary copy of the manifest. Its
EPUB-only mode skips PDF metadata processing. The standard Pandoc title
page replaces the optional imprint step. Neither of those Python steps
runs. The illustrated cover remains the original Rust cover. The title
page identifies the expanded edition.

```sh
work=$(mktemp -d)
sed 's/"imprint": {.*}/"titlePage": true/' book.build.json > "$work/book.build.json"
"$HOME/src/firstpair/publishing/scripts/build-library-book.sh" \
  --repo-root "$PWD" --config "$work/book.build.json" --epub-only \
  --dist "$work/edition"
unzip -tq "$work/edition/rox.epub"
```

Use only the screenshots made from the private build in an isolated
VS Code window. The guide tests check the listings and screenshot
paths. The [walkthroughs](editors/continuous/README.md#learn-in-vs-code)
use the same [four projects](examples/lessons/).

### Released Rust edition

```sh
cargo test --manifest-path rox/Cargo.toml            # the listings are those in examples/guide
cargo run --manifest-path rox/Cargo.toml --example guide   # what Rox prints is what the guide shows
"$HOME/src/firstpair/publishing/scripts/build-library-book.sh" --repo-root "$PWD"
```

The second needs the prover. The version is the one in `rox/Cargo.toml`. Generated files in `docs/book/build` and `docs/book/dist` stay out of Git.

## Publish

The commands below describe the earlier Rust edition. The expanded
guide and its screenshots are private.

Commit and push Rox, build from that commit, and then run this in `~/src/firstpair`:

```sh
publish_rox_guide() {
  npm run library:publish -- "$HOME/src/rox" \
    --title "The Rox Guide" \
    --kicker "Verified Rust with Rattle" \
    --accent "#b5431a" \
    --description "Find the lines of ordinary Rust that can panic, and prove that the others can't. Start in VS Code or on the command line, repair a function, write a rule and approve it, prove a loop, and check unsafe code and a project with other crates." \
    --source "https://github.com/querygraph/rox" \
    --tags "Rox,Rust,Rattle,AnTT,Formal verification,Panics,VS Code" \
    --lang en "$@"
}
publish_rox_guide --dry-run --no-build --no-smoke --no-deploy --no-icloud
publish_rox_guide --no-deploy
```

Then commit and push what that changed in First Pair, which deploys it. Compare the public [PDF](https://firstpair.org/rox/pdf/) and [EPUB](https://firstpair.org/rox/epub/) with the build, and open [the reader](https://firstpair.org/read/rox/) and [its chapters](https://firstpair.org/read/rox/chapters/).

## Published editions

- **0.2.1-44452d2c**, 2026-12-23: sends readers to the latest release instead of naming one, and warns about 0.2.0. It has 21 pages. First Pair published it in [43f16e5](https://github.com/firstpair/firstpair/commit/43f16e5). The public PDF and EPUB matched the build.
- **0.2.0-7c151140**, 2026-12-23: the first edition, with [Rox 0.2.0](https://github.com/querygraph/rox/releases/tag/v0.2.0). It has 21 pages and 15 chapters. First Pair published it in [d50aeee](https://github.com/firstpair/firstpair/commit/d50aeee). The public PDF and EPUB matched the build.
