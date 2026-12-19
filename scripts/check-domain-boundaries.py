"""Check the production Cargo graph. No registry/network or solver builds."""
import json
from pathlib import Path
import subprocess

ROOT = Path(__file__).resolve().parents[1]
SHARED = {"pitgun-contract", "pitgun-runtime", "pitgun-signing", "pitgun-policy",
          "pitgun-core", "pitgun-connect"}


def main():
    metadata = json.loads(subprocess.check_output(
        ["cargo", "metadata", "--locked", "--offline", "--format-version=1", "--no-deps"], cwd=ROOT))
    packages = {p["name"]: p for p in metadata["packages"]}
    edges = {name: {d["name"] for d in p["dependencies"]
                    if d["kind"] != "dev" and d["name"] in packages}
             for name, p in packages.items()}
    violations = []
    for root in sorted(packages):
        seen, queue = set(), [[root]]
        while queue:
            chain = queue.pop(0)
            name = chain[-1]
            if name in seen:
                continue
            seen.add(name)
            if root in SHARED and name not in SHARED:
                violations.append(" -> ".join(chain))
            queue.extend(chain + [dep] for dep in sorted(edges[name]))
        if not root.startswith("pitgun-racing-"):
            print(root, "=>", ", ".join(sorted(seen - {root})) or "-")
    if SHARED - packages.keys():
        violations.append("Missing " + ", ".join(sorted(SHARED - packages.keys())))
    if violations:
        raise SystemExit("\n".join(violations))


if __name__ == "__main__":
    main()
