# A storage decision on IEEE 14

Local evidence for [#416](https://github.com/loicbelec/pitgun/issues/416).
This is an artificial scenario using the public IEEE 14 model in
[pypowsybl.network](https://powsybl.readthedocs.io/projects/pypowsybl/en/stable/reference/network.html)
and the [AC load flow API](https://powsybl.readthedocs.io/projects/pypowsybl/en/stable/reference/loadflow.html).
All loads, policy thresholds and battery parameters used to construct the
experiment are test choices. No industrial data, real setpoints or network
operating limits are involved.

## Reproduce locally

From the repository root with CPython 3.11, a Rust toolchain and a compatible
pypowsybl wheel, use an isolated environment. The recorded run used macOS arm64.

```sh
python3.11 -m venv target/grid-qa/env
target/grid-qa/env/bin/python -m pip install --only-binary=:all: -r experiments/grid_connect/requirements.txt
cargo build --locked -p pitgun-connect --example grid-controller
target/grid-qa/env/bin/python -m unittest discover -s experiments/grid_connect -v
target/grid-qa/env/bin/python experiments/grid_connect/grid.py --record target/grid-qa/new.json
target/grid-qa/env/bin/python experiments/grid_connect/grid.py --replay target/grid-qa/new.json
target/grid-qa/env/bin/python experiments/grid_connect/grid.py --replay experiments/grid_connect/record.json
```

Record creates a new file exclusively. Choose a fresh name for each execution.
Replay recomputes from the recorded proposal, without a model, MCP, the Rust
controller or a running server. A new execution gets its own UUID. Equality
is checked within a run at the declared reporting precision. For CI without
the solver, run `python3 -m unittest discover -s experiments/grid_connect` and
`cargo test --locked -p pitgun-connect --example grid-controller`.

## Experiment

Each logical tick lasts 300 s. Start from a fresh IEEE 14 network each time,
disable external configuration, use OpenLoadFlow with distributed slack off
and require a single converged solution. The host models a battery behind
B3-L as a reduction in active demand at fixed reactive demand. Only battery
energy and exogenous inputs carry between these steady states.

| Tick | Gross demand at B3-L | Battery AC power | Active power at side 1 of L1-2-1 |
| --- | ---: | ---: | ---: |
| 0 | 94.2 MW | 0 | 156.883 MW |
| 1 | 109.2 MW | 0 | 169.746 MW |
| 2, fixed baseline | 109.2 MW | 0 | 169.746 MW |
| 2, applied | 109.2 MW | 15 MW | 156.883 MW |

The host opens one request after tick 1, above an illustrative 160 MW
threshold. The controller can choose zero or 15 MW. It sees the measurement,
threshold, permitted discharge and stored energy. It never sees the next
load. The host checks the requested action and applies it for tick 2. With
discharge efficiency 0.90 and a five-minute interval, delivering 1.25 MWh
draws 1.25/0.90 MWh from storage. The 5 MWh battery starts at 3 MWh and ends
at 14.5/9 MWh, above the 1 MWh reserve. The journal stores exact fractions
in Wh, and line readings rounded to the nearest kW.

The final net injection equals the starting value by construction. Returning
to the original flow is a consistency check. It says nothing about optimal
dispatch, voltage security, protection, battery ageing or dynamic stability.

## Boundary

The example binary links the same Rust participant as the game. Two
adapters share the experimental observation v1 with an exact schema
identity. Each invocation runs once using a loopback credential in
a private temporary directory. The small Python host exercises the required
MCP calls over HTTP, without production authentication, signed Authority,
the shared PostgreSQL queue or the hosted Verifier. Its digest function
covers this ASCII, integer-only fixture. A production adapter needs the
framework canonicalizer and durable authorization. A failed call aborts
this experiment. Late, duplicate, lost and restarted jobs under a shared
host and a multi-step storage trajectory remain open.

## One observation, two permissions

Build the example before running the Python tests to include both MCP calls.
The regular numerical recording still opens only the dispatch window.
The comparison test submits the same recorded measurement twice under
separate temporary assignments. The implementations are deterministic rules.

| Assigned role | Operation | Access | MCP reply tool | Expected output |
| --- | --- | --- | --- | --- |
| analyst | assess | advice | record_advice | `{"above_threshold":true}` |
| controller | dispatch | propose | propose_action | `{"discharge_kw":15000}` |

The experimental loopback connection `pitgun.local-mcp-runner-connection/v2`
requires a deadline and one grant for an exact execution. Its mission binds
role, operation, access and the id, version and canonical digest of both
input and output schemas. The binary pins [measurement](measurement.json),
[assessment](assessment.json) and [discharge](discharge.json). The relay
checks the assigned tool and validates the output before recording it.

The client checks registration before connecting. Discovery, claim and
receipt must agree on the grant for `pitgun.local-controller-job/v1`.
Only the host can apply a proposal. The analysis receipt cannot enter
the simulation as a dispatch. The local grant is an experimental private
fixture, without an Authority signature. No protocol change is required
for legacy Racing jobs or staging. There is no public schema publication.
