# Connecting a Pitgun participant

All three experimental modes require an explicit selection and an owner-only
regular file on macOS or Linux (maximum 4096 bytes, no symlink). Pass the path
on the command line. Never put a grant in a command, ticket or log.

| Mode | Network | Result |
| --- | --- | --- |
| `connect --check` | None | Checks the file, endpoint, identity and expiry |
| `connect --check-model` | Local Ollama inventory only | Checks one installed name and digest, without running inference |
| `connect --reference` | Local Pitgun MCP gateway only | Discovers jobs and proposes the deterministic Racing Keep policy |

## Reproduce a local reference run

Build with `cargo build --locked -p pitgun-cli`. In the corresponding game
checkout run `npm run setup:mcp` and `npm run playtest:mcp -- --reference --external-runner`.
Use its private configuration path with the native binary instead of starting
the TypeScript participant.

```sh
target/debug/pitgun connect --check --config /path/to/runner.private.json
target/debug/pitgun connect --reference --config /path/to/runner.private.json
```

Use `--once` with `--reference` for one discovery pass. Otherwise Ctrl-C
ends the participant. Choose the connected reference in Run plan before
starting an eligible race. Being connected does not select a strategist.
The isolated file-backed launcher and PostgreSQL pilot have different
readiness indicators. Both use the same controller tools.

For an Ollama assignment use the following check.

```sh
target/debug/pitgun connect --check-model --config /path/to/runner.private.json
```

The check reads only `http://127.0.0.1:11434/api/tags` with a two-second
timeout and a 32 KiB limit. It rejects remote models, duplicate names and
digest mismatches. No grant is sent to Ollama. An inventory match does not
measure inference latency or prove the provenance of a subsequent reply.
The hosted assignment still requires the existing TypeScript runner for
live inference. The Rust reference mode rejects every hosted assignment.

## Transport and recovery

The transport implements the gateway's stateless JSON subset of MCP
2026-07-28. It negotiates `server/discover`, correlates JSON-RPC replies,
bounds response bytes and deadlines, and refuses redirects and proxies.
Discovery lists at most one job. Each job is bound to the original run,
job ID, request digest, deadline and controller identity. The participant
checks for an existing resolution before claiming and uses the same stable
claim and proposal IDs as the deterministic TypeScript participant.
A dropped reply leads back to discovery with bounded backoff. A file change
requires restarting the participant. An unresolved claim can expire at
the gateway. Only the host seals and applies a proposal. The interactive
Verifier replays the recorded actions without contacting the controller.

The Racing policy is separate from the transport and the job lifecycle.
Its deterministic retry semantics must not be reused for a model without
a durable attempt record. No new observation schema or catalog is introduced.
Existing `demo`, `run`, `replay` and `subscribe` commands keep their contracts.
