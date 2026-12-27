#!/usr/bin/env bash
# Run from the repository root on the target machine. No pairing or model required.
set -euo pipefail

binary="${1:?path to pitgun}"
version="${2:?CLI version without the v prefix}"
target="${3:?native target triple}"
out="${4:-dist}"
host="$(rustc -vV | sed -n 's/^host: //p')"
if [[ "$host" != "$target" ]]; then
  echo "Expected a native runner for $target, got $host." >&2
  exit 1
fi
case "$target" in
  aarch64-apple-darwin|x86_64-apple-darwin|x86_64-unknown-linux-gnu) ;;
  *) echo "Unsupported release target: $target" >&2; exit 1 ;;
esac
test "$("$binary" --version)" = "pitgun $version"
package="pitgun-v$version-$target"
tmp="$(mktemp -d "${TMPDIR:-/tmp}/pitgun-release.XXXXXXXX")"
trap 'rm -rf -- "$tmp"' EXIT
mkdir "$tmp/$package" "$tmp/check"
cp "$binary" "$tmp/$package/pitgun"
cp LICENSE "$tmp/$package/"
python3 - "$tmp/$package/README.md" "$version" <<'PYTHON'
import os, pathlib, subprocess, sys
doc = pathlib.Path("docs/CONNECT_INSTALL.md").read_text(encoding="utf-8")
if 'package="pitgun-v' + sys.argv[2] + '-$target"' not in doc:
    sys.exit("Update the installation example to match this release")
sha = os.getenv("GITHUB_SHA") or subprocess.check_output(["git","rev-parse","HEAD"], text=True).strip()
repo = os.getenv("GITHUB_REPOSITORY", "loicbelec/pitgun")
root = f"https://github.com/{repo}/blob/{sha}/"
doc = doc.replace("](QUICKSTART.md)", "](" + root + "docs/QUICKSTART.md)").replace("](../apps/", "](" + root + "apps/")
pathlib.Path(sys.argv[1]).write_text(doc, encoding="utf-8")
PYTHON
# Avoid AppleDouble sidecars when packaging on macOS.
COPYFILE_DISABLE=1 tar -C "$tmp" -czf "$tmp/$package.tar.gz" "$package"
SECONDS=0
tar -C "$tmp/check" -xzf "$tmp/$package.tar.gz"
cli="$tmp/check/$package/pitgun"
test "$("$cli" --version)" = "pitgun $version"
"$cli" connect --help > "$tmp/help"
for flag in --production --staging --local --verbose; do
  grep -Eq "^[[:space:]]+$flag[[:space:]]" "$tmp/help"
done
"$cli" connect mechanic --help > /dev/null
"$cli" connect status --help > "$tmp/status"
grep -Fq -- '--staging' "$tmp/status"
grep -Fq -- '--local' "$tmp/status"
"$cli" demo racing --seed 42 --output "$tmp/bundle" > "$tmp/demo"
"$cli" replay "$tmp/bundle" > "$tmp/replay"
test "$(tail -n 1 "$tmp/demo")" = "$(tail -n 1 "$tmp/replay")"
tail -n 1 "$tmp/replay" | grep -Fx 'VERIFIED sha256:89dc458a7460056dd519f5cda74c55c2b2b47f7091f1309ae10d11a2eb46a64a'
test "$SECONDS" -lt 300
mkdir -p "$out"
mv "$tmp/$package.tar.gz" "$out/"
echo "$package verified in ${SECONDS}s."
