# Pitgun CLI Release Process

Pitgun CLI releases are immutable builds tied to an annotated Git tag and the
commit selected by that tag. The first distribution was `v0.1.0-alpha.1`.
Version `v0.1.0` targets native CLI users. Crates.io publication and game
activation are independent of this workflow.

## Before tagging

1. Merge the release-preparation pull request into `main`.
2. Confirm `build`, `racing-e2e`, and `wasm-golden-run` are green.
3. Confirm the release workflow built all configured target archives on the
   pull request.
4. Confirm the `pitgun-cli` package version is the tag without its leading `v`.
5. Run the workspace and packaged-binary quickstarts on at least one supported
   native target.

Rehearse the same package and smoke test locally on a supported host. Use a
clean checkout so the source links in the archive refer to the tested code.

```bash
cargo build --locked --release -p pitgun-cli
target=$(rustc -vV | sed -n 's/^host: //p')
bash scripts/package-cli.sh target/release/pitgun 0.1.0 "$target" target/rehearsal
```

This checks the archived executable, Connect destinations, diagnostics and
the seed-42 identity after replay. No relay or model is involved. Keep the
local archive separate from the three downloads produced by the tag build.

Never move or reuse a published release tag. Correct a faulty release with a
new pre-release or patch version.

## Publish

From an up-to-date `main` branch:

```bash
version=$(cargo metadata --no-deps --format-version 1 | jq -er ' .packages[] | select(.name == "pitgun-cli") | .version')
git tag -a "v$version" -m "Pitgun CLI v$version" && git push origin "refs/tags/v$version"
```

The `release-cli` workflow validates that the tag matches the Cargo package
version, builds the macOS and Linux archives, generates `SHA256SUMS`, verifies
the archives, and publishes a GitHub Release. A tag with a prerelease suffix
is marked as a pre-release. A plain version such as `v0.1.0` is stable.
Wait for the workflow to finish. Do not publish a second release manually.

## Validate the published release

On a clean supported machine:

1. Follow [the public quickstart](QUICKSTART.md), including checksum validation.
2. Confirm `pitgun --version` reports the tagged version.
3. Confirm the seed-42 demo reaches the published `VERIFIED` run identity in
   less than five minutes.
4. Confirm replaying the generated bundle succeeds in a fresh process.
5. Record the measured target and duration in the GitHub Release notes or the
   release-tracking issue.

Refresh the installation page from the three published downloads and
their shared checksum manifest. Check both `/connect` and `/connect/`.
Availability of the official pairing service is a separate rollout.
