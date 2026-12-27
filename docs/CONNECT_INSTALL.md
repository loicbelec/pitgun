# Install Pitgun Connect

Pitgun Connect ships inside the **pitgun** CLI from **v0.1.0-alpha.2**.
The first alpha predates Connect. The CLI is public. Pairing with Racing
requires access to an active protected pilot. No invitation or model is
needed to run a simulation and replay it on your machine.

**Source candidate.** The steps below describe the published alpha. A build
that lists `--local` and `--staging` in `pitgun connect --help` uses the
[new pairing workflow](../apps/pitgun-cli/CONNECT.md#pair-with-the-official-game).
On that build, use `pitgun connect --local` for a loopback playtest.
Wait for the corresponding HQ entry before trying the official game.

## 1. Check the archive before opening it

Use a fresh working directory. On macOS or Linux, check your machine with
`uname -sm`. Select the matching archive from the
[versioned release](https://github.com/loicbelec/pitgun/releases/tag/v0.1.0-alpha.2)
and save **SHA256SUMS** beside it. This shell snippet checks the matching
entry before extracting anything. Run it in the directory with those two files.

```sh
(
  set -eu
  case "$(uname -sm)" in
    'Darwin arm64')  target=aarch64-apple-darwin ;;
    'Darwin x86_64') target=x86_64-apple-darwin ;;
    'Linux x86_64')  target=x86_64-unknown-linux-gnu ;;
    *) echo "No matching archive" >&2; exit 1 ;;
  esac
  package="pitgun-v0.1.0-alpha.2-$target"
  archive="$package.tar.gz"
  expected=$(awk -v file="$archive" '$2==file { print $1 }' SHA256SUMS)
  test "${#expected}" -eq 64
  case "$target" in
    *darwin) actual=$(shasum -a 256 "$archive") ;;
    *linux*) actual=$(sha256sum "$archive") ;;
  esac
  test "${actual%% *}" = "$expected"
  test ! -e "$package"
  tar -xzf "$archive"
  "./$package/pitgun" --version
)
```

Expect `pitgun 0.1.0-alpha.2`. Stop on error. Linux requires glibc. The
archives have no publisher signature or Apple notarization. The checksum
checks integrity against the published list. Both come from the same release.
Respect operating system warnings. If you prefer to inspect and build the
source, check out tag `v0.1.0-alpha.2` and run
`cargo build --locked --release -p pitgun-cli` with stable Rust.

## 2. Run a local check

Open the extracted folder in a terminal, or use `target/release` for a source
build. The commands below run the binary from this directory. No system-wide
installation, administrator privileges or background agent required.

```sh
./pitgun connect --help
./pitgun demo racing --seed 42 --output ./pitgun-quickstart-run
./pitgun replay ./pitgun-quickstart-run
```

Compare the run identity with the [quickstart](QUICKSTART.md). These checks
exercise a fixed local example. They do not test an AI model or pair with a host.

## 3. Choose which local models to offer

Start [Ollama](https://ollama.com/download) on the same computer. Use an
installed local model with a compatible licence. Inspect the exact tags first.

```sh
ollama list
./pitgun connect models
./pitgun connect init
./pitgun connect mechanic
```

Select only models you intend to share. Run **init** once. If a profile exists,
use `./pitgun connect enable TAG` or `./pitgun connect disable TAG`. Inspect
changed weights before authorizing them again. The local host check in
**mechanic** can report offline when you only use the remote pilot.

## 4. Pair only when invited

In the [protected Racing HQ](https://staging.play.pitgun.com/), expand
**Engineering Team → Pitgun Connect**. In the terminal run

```sh
./pitgun connect --staging-team
```

Review the service, models and missions before selecting **Get pairing code**.
Enter the private code in the terminal within 90 seconds. Keep the process open.
Assign models in HQ and confirm the strategist in Run plan. Career unlocks
still apply. Pairings last up to two hours and can expire earlier. Disconnect
in HQ first, then press Ctrl-C. Use `--verbose` for timing diagnostics.

Inference runs on your computer. The relay carries model identities, selected
simulation context and replies. The simulation host controls which actions
can take effect. [Review the data flow and permissions](../apps/pitgun-cli/CONNECT.md)
before pairing. Never share a code, credentials or a personal model profile.
