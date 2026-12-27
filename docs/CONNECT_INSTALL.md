# Install Pitgun Connect

**Pitgun CLI v0.1.0** includes Connect. With [Ollama](https://ollama.com/download)
running on your computer, one terminal can serve several roles in a Racing
team. Check that the desktop game offers **Engineering Team → Pitgun Connect**
in HQ before pairing. You can play manually or run the local demo without
a model, a connection or a game account.

## 1. Check the archive before opening it

Use a fresh working directory. On macOS or Linux, check your machine with
`uname -sm`. Select the matching archive from the
[v0.1.0 release](https://github.com/loicbelec/pitgun/releases)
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
  package="pitgun-v0.1.0-$target"
  archive="$package.tar.gz"
  expected=$(awk -v file="$archive" '$2==file { print $1 }' SHA256SUMS)
  test "${#expected}" -eq 64
  case "$target" in
    *darwin) actual=$(shasum -a 256 "$archive") ;;
    *linux*) actual=$(sha256sum "$archive") ;;
  esac
  test "${actual%% *}" = "$expected"
  test ! -e "$package" && test ! -L "$package" || exit 1
  tar -xzf "$archive"
  test "$("./$package/pitgun" --version)" = "pitgun 0.1.0"
  printf 'Verified pitgun 0.1.0 in %s\n' "$package"
)
```

Expect `Verified pitgun 0.1.0` followed by the folder name. Stop on error. Linux requires glibc. The
archives have no publisher signature or Apple notarization. The checksum
checks integrity against the published list. Both come from the same release.
Respect operating system warnings. If you prefer to inspect and build the
source, check out tag `v0.1.0` and run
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

## 3. Connect your team

Start Ollama on the same computer. Run `ollama list` to check your installed
models. Choose a model that fits your hardware and review its licence first.
Connect does not download weights.

```sh
./pitgun connect
```

1. On first use, select the models to offer by number. Check the destination,
   model names, fingerprints and allowed missions in the terminal.
2. In [Racing](https://play.pitgun.com/) on desktop, open **Headquarters →
   Engineering Team → Pitgun Connect**. Select **Get pairing code** when
   the terminal is ready. Enter the private code at the hidden prompt within
   **90 seconds**. Keep it out of commands, screenshots and logs.
3. Keep the terminal open. Assign models to unlocked roles in HQ. Check the
   strategist in **Run plan** before racing. The host checks any proposed
   action. Hosted Gemini runs separately.
4. Choose **Disconnect** in the same HQ, then press **Ctrl-C**. A pairing
   lasts at most two hours and can end earlier. Request a new code to return.

Inference uses your computer. Model identities, selected observations and
replies pass through the relay. Keep Ollama private. Review the
[data flow and permissions](../apps/pitgun-cli/CONNECT.md) before pairing.

## 4. Check a connection

| Command | Use |
| --- | --- |
| `./pitgun connect models` | Compare installed and approved model fingerprints. |
| `./pitgun connect mechanic` | Inspect the local profile and Ollama. A local test host can be offline during remote play. |
| `./pitgun connect status` | Check official host compatibility without pairing or running a model. |
| `./pitgun connect --verbose` | Start guided pairing with timing diagnostics. |
| `./pitgun connect --staging` | Pair with the protected staging game if you have access. |
| `./pitgun connect --local` | Pair with a local playtest. |

An existing `PITGUN_MCP_LOCAL_PORT` selects the local playtest. Run
`unset PITGUN_MCP_LOCAL_PORT` before connecting to a hosted game. The
destinations are separate. Check a test host with `connect status --staging`
or `connect status --local`. If the relay is full, play manually or retry
later. [Service status](https://status.pitgun.com/) lists **Connect relay**
and **Hosted AI** when those checks are enabled.

To change your selection, disconnect first. Run `./pitgun connect enable TAG`
or `./pitgun connect disable TAG` using an exact local tag, then pair again.
Review changed weights before reauthorizing a model. Keep your local profile
in `~/.pitgun/connect.toml` private.
