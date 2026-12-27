# Connecting a Pitgun participant

## Before you pair

Pitgun Connect is an experimental command in the Rust CLI. A participant
asks a Model Context Protocol (MCP) host for work, checks the assignment,
calls a local model through Ollama and returns a bounded reply. The host
owns the simulation. The [standalone demo](../../docs/QUICKSTART.md) works
without pairing. [Install the CLI](../../docs/CONNECT_INSTALL.md) to start.
This page describes the **source candidate**. The published alpha uses
different defaults. Look for `--local` and `--staging` in `pitgun connect --help`
before following these instructions. The game must also offer Connect in HQ.
The [official game](#pair-with-the-official-game), [protected staging team](#pair-with-the-staging-team)
and [loopback playtest](#pair-a-model-with-the-local-hq) are separate destinations.

**Inspect the source checkout without a game, pairing code or running model.**
Cargo may download dependencies on the first run. These tests use synthetic
inputs. They reject an unlisted adjustment, a race submitted as practice,
and an action attached to advice.

```sh
cargo test --locked -p pitgun-cli --bin pitgun connect::practice::tests
cargo test --locked -p pitgun-cli --bin pitgun connect::analyst::tests
cargo run --locked -p pitgun-cli -- connect --help
```

| Question | What to check |
|---|---|
| Who initiates the connection? | The CLI makes outbound requests to a fixed HTTPS host by default. Use `--local` for loopback. Keep the Ollama port private. |
| What gets shared? | In local team selection, review the enabled model tags, digests and missions before entering the code. The host receives those identities and submitted replies. Ollama gets the adapter's model input. [Inspect the data path](../../docs/OBSERVATIONS_AND_CONTEXT.md). |
| Can the host install a tool? | [Adapter selection](../../crates/pitgun-connect/src/contract.rs) is limited to compiled contracts. The offer cannot provide executable code or a model URL. |
| What stays on disk? | The optional [permissions profile](#profile-v1) and local attempt markers have different purposes. The host keeps its own job records. Model runtimes and host logging are separate from Connect. |
| How do I stop? | Stop the CLI with Ctrl-C and disconnect the participant in HQ. Disconnect ends the pairing. Previously accepted decisions remain recorded. |
| What does verification establish? | A run can replay accepted actions. Matching local weight digests does not prove which model produced an answer or guarantee repeatable inference. |

### Three Racing roles, four operations

| Assigned role | Operation | Effect |
|---|---|---|
| Performance Analyst | [Practice plan](src/connect/practice.rs) | Suggest a tyre programme and an offered setup for FP1–FP3. The player may apply the draft and starts the session separately. |
| Performance Analyst | [Post-session report](src/connect/analyst.rs) | Explain measured performance after a session. Advice only. |
| Trackside Engineer | [Live review](src/connect/analyst.rs) | Highlight what to watch during a session. Advice only. |
| Race Strategist | [Strategy decision](src/connect/racing.rs) | Propose a permitted change or keep the plan within a decision window. The host resolves it. |

The local HQ assigns one model to the Performance Analyst. Planning uses a
draft and earlier evidence. Reporting uses completed laps. Each operation
has its own input, output and permission checks. The on-disk model profile
controls which weights you allow on this computer. It does not define what
the model sees.

## What the model sees

Start with the [five live and final advice examples](src/connect/analyst/session.examples.json).
Each example pairs a synthetic observation payload with the JSON context and
instructions that Connect prepares for inference. The practice and strategy
examples below cover five more cases. Run all the adapter checks from the
repository root without Ollama, credentials or a running game.

```sh
cargo test --locked -p pitgun-cli --bin pitgun connect::
```

In the first example, lap 2 takes 23,226 milliseconds. The model sees
23.226 seconds. The peak thermal power loss of 325 basis points becomes
3.25%. That peak is measured over the whole lap. It cannot establish why
the car lost time on the straight. The rival time is an estimate. A possible
HQ check concerns only the player's own equipment.

| Mission | Input to the model | Allowed reply |
|---|---|---|
| Performance Analyst after a session | One or two completed laps, setup, available power loss and an optional matched section | [One hypothesis and a test](src/connect/analyst-output.json) |
| Trackside Engineer during a session | Thermal event, two revealed laps and setup | [One focus and what to monitor](src/connect/trackside-output.json) |

The final example omits a wear reading. Connect removes wear from the allowed
choices. The host supplies evidence links and measured live deltas. Neither
mission grants permission to change a setup or request a stop. The
[Racing adapter](src/connect/analyst.rs) handles these units and limits.
The generic participant transports the observation and enforces the assigned
mission. Keep domain-specific fields in the adapter when adding a new domain.

### How practice differs from a race decision

The [practice examples](src/connect/practice.examples.json) start with FP1
and no previous runs. FP2 and FP3 add earlier evidence. The host supplies
the legal setups. The model sees only changed values under each adjustment
ID. An empty `keep` preserves the setup. The `current` tyre choice preserves
the draft. Bonuses are fixed. The participant cannot apply a setup or
start a session. The player reviews the draft.

In the [strategy examples](src/connect/strategy.examples.json), lap 36
ended on soft tyres. Medium is planned for laps 37–38 and hard for laps
39–53. The historical rival stop is visible without a driver ID. With
permission to pit, the strategist may propose an earlier stop on an
offered tyre. This replaces the remaining stops. In the second case only
`keep_plan` with a null tyre is legal. The host checks proposals against
the actual decision window.

Each of these files includes the input, expected model context, version
and digests of the instructions and output schema. The tests reconstruct
the projections using the [practice](src/connect/practice.rs) and
[strategy](src/connect/racing.rs) adapters. These checks measure agreement
on the request. Evaluating a model's choices requires a separate benchmark.

## Connection modes

The default interactive command targets the official game. Explicit modes preserve the older test workflows. File-based modes require an owner-only
regular file on macOS or Linux (maximum 4096 bytes, no symlink). Pass the path
on the command line. Never put a grant in a command, ticket or log.

| Mode | Network | Result |
| --- | --- | --- |
| `connect --local` | Private loopback playtest and Ollama | Checks the requested tag and weights locally, then waits for a one-time HQ code |
| `connect --list-models` | Local Ollama inventory | Lists eligible tags without a grant or a model call |
| `connect --pair MODEL` | Private loopback playtest and Ollama | Reads a short code from stdin and participates until revoked or expired |
| `connect` or `connect --production` | Official game and local Ollama | Review the destination, model list and permissions, then enter the one-time HQ code |
| `connect --staging` | Protected staging team and local Ollama | Review enabled models and missions before using the temporary HQ code |
| `connect --pair-staging mistral:7b` | Assigned staging strategy pilot and local Ollama | Exchanges the HQ code in memory for a single controller grant |
| `connect --ollama` | Local MCP gateway and Ollama | Executes an assigned local job using a private file |
| `connect --check` | None | Checks the file, endpoint, identity and expiry |
| `connect --check-model` | Local Ollama inventory only | Checks one installed name and digest, without running inference |
| `connect --reference` | Local Pitgun MCP gateway only | Discovers jobs and proposes the deterministic Racing Keep policy |

## Choose the models this computer may run

After building the CLI, start Ollama and run these commands from the framework checkout.
With a selectable team, the first interactive launch offers to create a private profile if none exists. You may also prepare it in advance.

```sh
target/debug/pitgun connect models
target/debug/pitgun connect init
target/debug/pitgun connect mechanic
target/debug/pitgun connect --verbose
```

The last command targets the official game. For a local bench use `--local --verbose`.
Choose numbers separated by commas at the prompt. For a scripted first setup,
use `connect init --model mistral:7b --model mistral:instruct` instead of the
interactive command. Initialization records eligible installed models and
enables only the selected tags. It refuses to overwrite an existing profile.
Use exact tags in later commands.

| Command after `pitgun connect` | Behaviour |
| --- | --- |
| `models` | Compare the installed inventory with recorded permissions and fingerprints. |
| `enable TAG` | Pin a newly installed tag or re-enable an unchanged model. |
| `disable TAG` | Revoke a tag without contacting Ollama or the host. |
| `mechanic` or `doctor` | Inspect the profile and local models. If the host offers a pairing, check every requested model before entering a code. |
| `status` | Test official host compatibility. Use `status --staging` or `status --local` to check a different host. No private pairing state or capacity is reported by the hosted endpoint. |
| `--verbose` | Show each phase on stderr with the mission, model, short request and model fingerprints, time spent in the previous phase, remaining budget and recorded inference duration. |

The diagnostics never redeem a code, claim a job or run a model. `mechanic`
checks local settings and loopback. Hosted `status` sends an empty discovery request. An offline host or an existing pairing leaves the offer
untested. A successful local check in that case only covers this computer.
Set `PITGUN_MCP_LOCAL_PORT` to the port printed in HQ when it differs from 5316.

A changed digest blocks the model. Compare the full pinned and installed
digests in `models` before using `enable TAG --accept-change`. To approve
different weights, restart any host still advertising the old digest.
Changing the profile invalidates a running participant at its next check.
Disconnect in HQ, restart the participant and pair again. An already
submitted action stays recorded.

### Profile v1

`~/.pitgun/connect.toml` is a private, owner-only file (0600) in a private
directory (0700). This example uses a synthetic digest. Generate the file
locally to capture the installed fingerprints.

```toml
version = 1

[providers.ollama]
enabled = true

[execution]
max_concurrent_inferences = 1

[[models]]
provider = "ollama"
model = "mistral:7b"
digest = "sha256:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"
enabled = true
```

One participant processes one inference at a time. The provider switch
overrides individual tags. Unknown fields, duplicate tags, unsupported
versions, unsafe permissions and symlinks fail closed. Changes are written
through a temporary file in the same directory. Keep the file in place and
disable tags to revoke permissions. Removing the entire file restores the
legacy guided mode on the next launch.

The allowlist limits Ollama use across paired and file-based execution.
`--check` remains an offline structural check. `--check-model` also enforces
local permissions. Reference controllers need no Ollama profile.
The host retains mission assignment, contracts, deadlines and authority to
apply decisions. A model permission alone grants no assignment. The file
contains no host URL, role mapping, code, prompt, key or telemetry.

### Provider credentials on macOS

For future personal providers, `connect credentials set openai` prompts
without echo. Use `google` for Gemini. A secrets manager can pipe one key
through `--stdin`. Never put the key in shell arguments or the TOML file.
`connect credentials status openai` reports presence and
`connect credentials remove openai` deletes that credential.
Only these explicit commands access macOS Keychain under service
`io.pitgun.connect`. Other platforms refuse storage. No remote inference
is enabled and local Ollama needs no key.

## Pair a model with the local HQ

This experimental exchange is for one trusted operator on one machine. Do not
expose the Vite server or Ollama to a network. In the game checkout run `npm run setup:mcp` once and then
`npm run dev:connect` (defaults to `mistral:7b`). Use `npm run dev:connect -- --model TAG` to choose another installed model. With Ollama already running
and that model installed, run these commands from the framework checkout.

```sh
cargo build --locked -p pitgun-cli
target/debug/pitgun connect --list-models
target/debug/pitgun connect --local
```

The native client reads a `pitgun.local-pairing-offer/v1` descriptor from
`POST /__pitgun-connect/describe` on loopback. It contains only the schema,
the Ollama identity (tag and digest) and a scoped advice flag. It cannot
supply an endpoint, token, code, job or executable. The installed weights
must match before the code prompt and after redemption. Only the existing
redeem flow can issue a credential. An unreachable HQ never triggers a
remote connection. Older local hosts can still use `connect --pair MODEL`.

Open Engineering Team → Pitgun Connect in HQ and request a code. Type the eight
digits at the terminal prompt within 90 seconds. The local exchange uses only
127.0.0.1 on port 5316. For a different loopback port, set
`PITGUN_MCP_LOCAL_PORT` on both processes. The runner checks the model name,
local digest, assigned endpoint and deadline before warming up. Select Local AI
for Race Strategist when unlocked and confirm in Run plan. With `--paired-advice` the same participant handles enabled read-only
missions and strategy. Select each role separately. Career unlocks still apply.
Omitting this game flag retains the earlier single-machine analysis path.

The code is single-use with five attempts. The controller grant stays in memory
for up to four hours. Disconnect rotates it at the gateway, including for an
offline client. A stopped participant must be disconnected and paired again.
During pairing only small attempt markers persist in `~/.pitgun/standalone-runner` under a
private Unix directory. These bind job, run, digest and deadline. No prompt,
token or telemetry is written there. The local server still owns the job audit.
This local flow does not authenticate a public user or a hosted career.

## Choose models in a local application

A host supporting `pitgun.local-pairing-offer/v3` can offer a choice of
models for each role. Initialize the profile first. Connect checks every
enabled pin locally and displays the list and requested advice missions.
Entering the code confirms sharing those model names and digests with
that loopback host for advice and decisions. Cancel before entering the
code if the list is wrong. Never enter a provider key at the code prompt.

For Racing, start the game checkout with `npm run dev:connect -- --team-models`.
Run the following in the framework checkout. Skip the first command for
an existing profile and review it with `connect models` instead.

```sh
target/debug/pitgun connect init
target/debug/pitgun connect mechanic
target/debug/pitgun connect --local --verbose
```

Pair once and keep the process running. In HQ open Engineering Team and
select an enabled model at each unlocked seat. Use the tooltip to tell
models from the same provider apart. Change assignments between
weekends without restarting Connect. A change to local permissions still
requires a fresh pairing.

The offer lists exact read-only missions. The participant rejects unknown
contracts, duplicate missions and action permissions on advice routes.
`pitgun.local-model-selection/v1` carries the confirmation, the same missions
and 1–16 enabled local model identities. No inventory is sent on discovery.
The original connection shape retains the first model for compatibility.
Selection uses the actual job identity and checks that identity against
the confirmed set and the current inventory. The trusted local host owns
the per-execution role bindings. It cannot supply a model URL or program.

#### Local team with explicit proposal permission

The opt-in local team host uses `pitgun.local-pairing-offer/v4` when
it needs a scoped proposal. It lists one additional `proposal_mission`.
Read the operation and access printed alongside each model before entering
the pairing code. Confirmation uses `pitgun.local-model-selection/v2`.
An older offer cannot add that permission at job discovery. The compiled
adapter must match the full mission, including both schema digests.

In the Racing example, `race-strategist / review-plan` receives one
bounded strategy observation. The model returns one offered choice and
one evidence key. An early service can move only the next planned stop
or replace the remaining strategy. Keeping the plan remains available.
The game owns the deadline, resolution, simulation and receipt.
A proposal recorded by Connect is still awaiting native application.
The hosted pilot and read-only advice missions retain their existing scope.

For structured inference with local `qwen3` and `qwen3.5` tags, Connect
requests [direct answers](https://docs.ollama.com/capabilities/thinking)
using the top-level Ollama field `think: false`. The serialized request
digest covers this change. Generation still uses 256 tokens, a 2,048-token
context, temperature zero and seed 7. Other model tags omit the field.

Selectable advice and scoped proposals can use spare time before their original deadline to
load the requested weights. This step is cancellable and bounded to ten
seconds. Generation still has at most eight seconds. The verbose PREPARE
and INFERENCE events distinguish the two. Recorded inference duration
excludes preparation. Legacy unscoped control jobs get no extra preparation window.
Different models may compete for memory or miss a deadline.

For each recorded paired job, the default output identifies the role, operation,
model and elapsed time since Connect received it. A recorded proposal still
needs to be accepted by the host. Failures name the phase and a bounded
reason, such as a timeout or an invalid answer. The diagnostics omit prompts,
replies and credentials. Use `--verbose` to tell model preparation from
generation and submission. If no RECEIVED event appears, check the host
console first. Work can be declined or cancelled before Connect sees it.

The catalogue stays local to one pairing. A lost or expired pairing needs
a new code. Fixed assignment modes and the closed staging pilot do not
accept this exchange. The IEEE 14 example exercises separate deterministic
missions and does not implement the browser selector.

## Use fixed model assignments in one process

On the local game bench, start the host with fixed assignments. For example:

```sh
npm run dev:connect -- --race-team --model mistral:7b --analyst-model mistral:7b --trackside-model mistral:instruct
```

Run **one** `target/debug/pitgun connect --local` in the framework checkout. Check the
printed assignments before entering the code. The primary model handles
decisions. The performance analyst handles practice planning and post-session
analysis. The trackside role handles live observations. Omitted overrides
inherit the primary tag at launch. Reconfigure by restarting the bench and
pairing again. Select each unlocked role in HQ. A different digest requires
a new selection for that role.

With either override the private launcher advertises a bounded
`pitgun.local-pairing-offer/v2`. Each entry in `advice_routes` pairs a complete
mission (role, operation, access and both contract identities) with an Ollama
tag and digest. The CLI verifies compiled adapters and installed models before
asking for the code and echoes the routes on redemption. The gateway requires
an exact match. Old clients and explicit `--pair MODEL` cannot redeem this
offer. Single-model launches still use v1.

The Rust participant checks each discovered job against that fixed selection.
A missing route, changed tag or changed weights cannot trigger another model.
Only the primary model is preloaded. Additional models load on demand.
This tests sequential routing and cancellation on loopback. It does not
enable parallel inference, remote providers or dynamic editing from HQ.

## Pair with the official game

One process can serve multiple unlocked roles. In this candidate the official
target is `https://api.pitgun.io/v1/team`. Start Ollama and run `pitgun connect`
in an interactive terminal. Before entering any code, check the destination,
the model names and fingerprints and the missions requested by the host.
If this is the first run, choose the installed models to enable by number.
The profile stays in `~/.pitgun/connect.toml`. A changed model requires
explicit approval. The CLI never installs models on your behalf.

1. In the official game, open **HQ → Engineering Team → Pitgun Connect**.
2. Select **Get pairing code** and paste the private one-time code into the
   terminal within 90 seconds. Terminal input is hidden. Entering the code
   confirms sharing the listed identities for the listed missions.
3. Choose a model per unlocked role in HQ. Keep the terminal running.
   Add `--verbose` for timings without prompts or credentials.
4. Choose **Disconnect** in the same HQ to revoke the connection immediately.
   A pairing lasts at most two hours. If the process disappears, its slot is
   released after 90 seconds without contact. Request a fresh code to return.
   When no slots are available, play manually or retry later.

There is no automatic switch between hosts. The old `--production-team` and
`--staging-team` options remain aliases. An existing `PITGUN_MCP_LOCAL_PORT`
still selects loopback and conflicts with a hosted flag. Unset it for remote
pairing. Scripts must choose a destination explicitly and preselect models.
Never put a pairing code in a command, URL, log or issue.

The paired CLI asks for work with a bounded wait of up to four seconds.
A new job wakes the request. Each job gets a separate validated MCP channel.
The server retains control of the deadline and decides whether to accept a
proposal. A received proposal alone does not demonstrate a verified outcome.

### Beyond Racing

The [CLI composition root](src/connect.rs) installs the Racing adapters.
The participant checks the offered input and output contracts, model permission
and execution scope before asking Ollama for a response. The
[grid example](../../experiments/grid_connect/README.md) composes different
adapters. An arbitrary server URL cannot enable a new domain or install code.
A future hosted application needs its own trusted destination and matching
compiled adapters.

## Pair with the staging team

For invited operators during an open test window. Use an existing Connect
profile and start Ollama on the same computer. Check the models first.

```sh
target/debug/pitgun connect mechanic
target/debug/pitgun connect --staging --verbose
```

Open the [protected staging game](https://staging.play.pitgun.com/) on desktop.
Once team access is enabled on the signed career, your existing developments
determine which roles you can assign. Pairing does not unlock any roles.
In HQ, open **Engineering Team → Pitgun Connect**,
request a code and review the advertised model names, fingerprints and
missions in the terminal. Enter the code within 90 seconds only if you agree.
Choose the model for each role in HQ. Confirm the strategist in Run plan.

Connect makes outbound HTTPS requests to `https://api.staging.pitgun.io/v1/team`.
The relay handles model identities, selected observations, advice and decisions
in memory. Ollama runs inference on your machine.

During the protected test window, each player pairs a separate browser
profile with their own Connect process. Tabs in one profile share a team.
Use different profiles or devices to test concurrently. A secure cookie
links the browser profile to the team. Keep the code private.

Pairings last up to two hours and end sooner if the deployment expires.
Disconnect in your HQ before changing careers or closing the terminal.
This releases your team while other testers stay connected. Stopping the
process alone leaves the slot reserved until revocation or expiry.
Eligible results in the signed game can reach the staging leaderboard
after independent verification. Use the staging root for this test.
The historical unranked rehearsal is separate.

## Pair with an assigned staging weekend

This mode needs a matching gateway, private browser relay and weekend
provisioned with `--pair`. Building this branch does not activate the service.
The operator reserves one eligible race for one test account for up to two
hours. Start Ollama with the approved weights already installed, then run

```sh
target/debug/pitgun connect --pair-staging mistral:7b
```

In the assigned test browser, open Engineering Team → Pitgun Connect.
Request a code and enter the eight digits at the terminal prompt within
90 seconds. Never put the code in arguments, logs or chat. The CLI checks
the installed tag and digest, contacts only the pinned HTTPS gateway
`https://api.staging.pitgun.io/v1/mcp` for the exchange and
MCP calls, and runs inference via local Ollama. Keep the terminal open.
The API health route only checks ingress. An offline pilot requires a new
operator slot. Never send a pairing code to the previous Authority route or
the production registry.
The browser waits for actual MCP polling before showing Connected. Select
Local AI for Race Strategist and confirm the choice in Run plan.

A pending code allows five attempts and is invalidated on gateway restart.
After exchange the controller credential is held in process memory. Losing
the reply, stopping the process or failing warmup after issuance requires a
fresh operator assignment to start another controller. Disconnect revokes
the assignment. A gateway restart alone preserves the issued grant. There
is no remote access to analyst tools or practice planning in this mode.
Model identity is declared and checked against inventory, not attested.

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

For separate-process testing without a code, launch the game with
`npm run playtest:mcp -- --model mistral:7b --external-runner` and use its private file.

```sh
target/debug/pitgun connect --check-model --config /path/to/runner.private.json
target/debug/pitgun connect --ollama --config /path/to/runner.private.json
```

The inventory check reads only `http://127.0.0.1:11434/api/tags` with a two-second
timeout and a 32 KiB limit. It rejects remote models, duplicate names and
digest mismatches. No grant is sent to Ollama. An inventory match does not
measure inference latency or prove the provenance of a subsequent reply.
Hosted **file** assignments still require the TypeScript runner for live
inference. Rust file execution rejects them. Use `--once` in file mode
for a single discovery pass. Keep the terminal open during gameplay otherwise.

## Transport and recovery

The transport implements the gateway's stateless JSON subset of MCP
2026-07-28. It negotiates `server/discover`, correlates JSON-RPC replies,
bounds response bytes and deadlines, and refuses redirects and proxies.
Discovery lists at most one job. Each job is bound to the original run,
job ID, request digest, deadline and controller identity. The participant
checks for an existing resolution before claiming and the reference path reuses stable claim and
proposal IDs. Ollama jobs reserve an exclusive, durable attempt marker before
claiming. Restarting after a crash can lose the opportunity but cannot repeat
the call while the marker is intact. In file mode markers live in a private
`standalone-runner` directory beside the file.
A dropped reply leads back to discovery with bounded backoff. A file change
requires restarting the participant. An unresolved claim can expire at
the gateway. Only the host seals and applies a proposal. The interactive
Verifier replays the recorded actions without contacting the controller.

The Racing policy is separate from the transport and the job lifecycle.
The current Racing adapter checks the v1/v2 request and projects only the
model context used by the SDK. Before sending the reply it rechecks the open
job, identity, observation and deadlines. Decision inference gets at most eight seconds,
bounded by the remaining grant and job time with 250 ms reserved. The host can
close earlier. A late result cannot replace its sealed fallback. No new observation schema or catalog is introduced.
Existing `demo`, `run`, `replay` and `subscribe` commands keep their contracts.

## Participant and domain adapters

The executable registers trusted adapters in `src/connect/racing.rs`.
Transport and controller execution live in the standalone
[pitgun-connect library](../../crates/pitgun-connect/src/lib.rs).
The player picks a model. The host supplies a scoped request, and the
application selects its contract from a fixed allowlist. Unsupported model
versions or ambiguous routes are refused before claim. This change adds
no permissions to the hosted pilot. See the
[review and reproduction notes](../../docs/FRAMEWORK_AUDIT_2026-12-19.md).

## Experimental post-session and live advisors

Local code redemption advertises `scoped_advice`. On the opt-in game bench
the paired host can issue one advice grant at a time via MCP discovery.
The execution and entire mission must match a single compiled adapter.
The participant uses the existing loopback URL and bearer with the assigned model. The
`X-Pitgun-Advice` job selector is confined to this mission. It disambiguates
tools for the same execution and grants no authority on its own.
Only `record_advice` can complete this mission. The next discovery cycle
has no selector. A legacy assigned-weekend pairing or an ordinary file cannot gain this
permission by receiving a new grant in discovery.

Paired advice retains the same eight-second inference cap, including loading.
During paired advice, the CLI checks the original claim and observation
every 250 ms while awaiting Ollama. A closed review (HTTP 410) drops the
pending HTTP future and schedules discovery after 50 ms. A revoked pairing
(401 or 403) stops the participant. The strategy deadline never moves.
A provider may still take time to release compute.

For comparison, the older bench uses `--pair` with `PITGUN_NATIVE_ANALYST_BIN`
set to the absolute path of this CLI. It launches a separate
`connect --ollama --once` process with a private scoped loopback v2 file.
Leave that variable unset when using `--paired-advice`.

The Racing composition root accepts the [original lap summary](src/connect/analyst-input.json)
at 0.1.0. Local post-session advice also accepts the
[enriched summary](src/connect/performance-input.json) at 0.3.0.
Both use the [same reply](src/connect/analyst-output.json) at 0.1.0.
Keep the game gateway copies identical. A mismatch fails before
model preparation. The generic participant knows no Racing fields.
Times, tyre wear and sliders cross the boundary as integer milliseconds,
basis points and thousandths. The prompt restores seconds, percent and
unit sliders. IDs and credentials stay out of the projection.

Only the 0.3.0 final report includes player era and installed engine,
peak observed power loss per lap, and optionally a matched straight on two
successive laps against one estimated trajectory. Missing readings are null.
The Racing host checks whether the player could investigate a specific engine
development, without sending inventory, prices, a balance or a rival identity.
The adapter restores seconds and percentages, and spells out the direction of
the gap. The host displays the delta from the evidence even if the model
misreads it. The hypothesis remains advisory. The prompt version is
`pitgun.racing-session-advice/v3`. Rebuild the CLI before restarting the
local host. Existing 0.1.0 post-session jobs still use the earlier prompt.

Both current profiles send `wear_used_pp`, the percentage points consumed
within each lap. For example, 12.1% at entry and 15.34% at exit give 3.24 pp.
If either endpoint is missing or the counter drops, the model sees null.
The observation retains the final counter for validation. A measured zero
stays zero. Rebuild both sides together when moving from summary 0.2.0.

A completed lap is an observation. The game asks the Trackside Engineer for
advice only when the player has a new thermal event and two comparable laps.
A quiet run can finish with no live calls. For example, the game can observe
a tyre leaving its operating window, then discard the candidate if the tyre
returns to that window before the line.

The [Racing input](src/connect/trackside-input.json) identifies the event as
`engine_derating`, `tyres_hot` or `tyres_cold` with an explicit `trigger_lap` (0.2.0).
Normally the transition occurs on the second lap of the pair. At the first
comparison the opening lap also qualifies if its event is still active.
Later pairs cannot revive a missed transition.
The Racing adapter checks `trackside-engineer/live-review`, the contract
digest and the `trackside-events-v3` sequence (completed lap minus one).
The prompt is `pitgun.racing-trackside-advice/v3`. The
[live reply](src/connect/trackside-output.json) stays unchanged. Upgrade the
game host and CLI together. The generic Connect transport never infers which
thermal events matter or when to request advice.

The live prompt asks for one metric
and what to watch next. The game supplies the readings. Session-end
advice can instead propose a setup comparison for the next session.
Neither route can change a plan or apply a strategy decision.

### Practice proposals

The Racing adapter registers `performance-analyst/practice-plan` with
[practice input](src/connect/practice-input.json) and
[practice advice](src/connect/practice-output.json). The input describes
the draft and earlier free practices with up to three measurements each.
A planning request has a separate execution ID at tick zero. The adapter
rejects races, unordered sessions and measurements beyond a prior run.
The projection converts integer milliseconds and basis points into seconds
and percentages. The v2 practice contract also carries the point budget,
fixed bonuses, slider permissions and current setup. Use the matching game
gateway and client together. Keep both JSON artifacts identical.

The prompt lists only the offered adjustments. The adapter checks the
budget and locked sliders and restricts the response to an offered ID,
a tyre programme (five experiments or the current draft), a measurement
and a short reason. The game reconstructs the chosen settings from its
own options. It shows the actual changes for player approval. The free
text remains in the console. Connect cannot apply a draft or start a run.

This development bench trusts the local game to release the right session.
The hosted path needs its own issuer, revocation and replay checks.
