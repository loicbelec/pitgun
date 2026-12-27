# Execution and service boundaries

CLI v0.1.0 destinations and service boundaries. Deployment is independent of
the CLI version. Consult [service status](https://status.pitgun.com/) for
availability. This inventory describes responsibilities and public entry points.
It grants no service access. The local demo runs without any of these hosts.

| Component · owner | Role and storage | Entry point and maturity at review |
|---|---|---|
| [CLI](../apps/pitgun-cli) · pitgun | Local compute and replay, files in the selected output directory | [Native CLI v0.1.0](CONNECT_INSTALL.md) |
| [Connect](../crates/pitgun-connect) · pitgun | Outbound participant, local model permissions and attempt markers | [Official game, staging and local modes](../apps/pitgun-cli/CONNECT.md#pair-with-the-official-game) in v0.1.0 |
| Browser worker · pitgun-game | Executes selected WASM, keeps career and recovery state in browser storage | [Racing](https://play.pitgun.com/), released and staging builds differ |
| [Authority](../services/pitgun-authority) · pitgun | Checks eligibility and issues a signed execution envelope, backed by PostgreSQL | Deployed in production and staging, authority.pitgun.com/v1 and authority.staging.pitgun.io/v1 |
| [Verifier](../services/pitgun-verifier) · pitgun | Consumes pending evidence, replays pinned workloads and records verdicts in PostgreSQL | Internal worker in production and staging, no public client endpoint |
| Leaderboard · pitgun-game | Submissions, verified results and rankings in PostgreSQL | Production and staging, leaderboard.pitgun.com/v1 and leaderboard.staging.pitgun.io/v1 |
| Engineer · pitgun-game | Hosted inference adapter with quota and cache, independent of local model pairing | Game relay /api/engineer.php, production and staging |
| Team relay · pitgun-game | Short-lived pairing and job state, retained execution reservations | Official destination api.pitgun.io/v1/team when HQ enables pairing. Protected staging uses api.staging.pitgun.io/v1/team. |
| [Gateway](../services/pitgun-gateway) · pitgun | Legacy event ingestion to PostgreSQL, separate from signed verification | Production service, historical telemetry.pitgun.com/ws interface. No staging gateway in this review |
| [Schemas](https://schemas.pitgun.io/) and [catalog](https://catalog.pitgun.io/) · pitgun | Published versioned files for validation and resource selection | Static publications, no inference |
| Storage and observability · infra-vps | PostgreSQL per environment, internal metrics and logs | Operator infrastructure. QuestDB belongs to earlier experiments and is not required for the signed path |

Container presence does not imply that all clients use a feature. The racing
game chooses the subset of eligible results to submit. Only the verifier can
issue an independent replay verdict. The leaderboard separately decides which
results qualify for display. Verification covers recorded effects and results,
not the identity or reasoning of the model. The [framework boundaries](FRAMEWORK_BOUNDARIES.md)
explain which parts can transfer to other domains.
