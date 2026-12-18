# Connecting an external controller

The experimental native command currently checks a participant file offline.
No pairing, network traffic, discovery, claims, local inference or model verification occurs.
An accepted file cannot establish server availability, access rights or model readiness.

```sh
cargo run --locked -p pitgun-cli -- connect --check --config /path/to/runner.private.json
```

Supply only the path on the command line. Use a private directory and a regular
owner-only file on macOS or Linux (maximum 4096 bytes, no symlink). The CLI
rejects other platforms until they have an equivalent ownership check.
Use a file issued by the pilot. A host or server assignment has a different
purpose and is rejected. Never attach participant files to tickets or logs.

## Compatibility

| Command | Current scope |
| --- | --- |
| demo racing | Built-in, versioned workload and immutable run bundle |
| run racing | Resolved batch scenario, optional persistence |
| replay | Independent validation of supported Run Bundle V1 artifacts |
| subscribe | Existing UDP and WebSocket telemetry pipeline |
| connect --check | Participant configuration preflight only |

The interactive service uses a separate pinned replay path in the Verifier.
A controller proposes an action. The simulator validates and applies it.
Verification reuses recorded decisions without running the controller again.

## Boundary for the native participant

The [TypeScript runner](https://github.com/loicbelec/pitgun-game/blob/9674b0e/services/engineer-api/mcp/standalone.ts)
is the current transport reference. Keep its versioned local and staging
connection files. This preflight accepts canonical loopback URLs only locally
and pins the closed pilot to its exact HTTPS endpoint and enrolled model.
It also rejects expired optional local deadlines and duplicate fields.
Profile restrictions belong to enrollment, independent of Racing physics.

Next, test outbound discovery, claim, deadline, duplicate and reconnect
semantics against a deterministic controller before introducing Ollama.
Keep domain projections and prompts out of the transport. Reuse catalog
and observation identities. A second domain is required before stabilizing
the shared envelope. Track implementation in [#514](https://github.com/loicbelec/pitgun/issues/514).
