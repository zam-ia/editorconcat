# Concat Cloud / LAN render protocol — RFC 0.1

Status: local manifest prototype only. No server, no cloud provider integration, no deployment, no billing, no customer media transfer. Prefer a LAN worker owned by the user first. A free GPU workstation is not assumed.

## Trust boundary and parity
The GUI must export a versioned normalized render plan with original asset references, exact output settings, timeline, effects, transitions, titles, fonts, LUTs, audio and color metadata. A worker pinned to the same engine/build must reconstruct the same request; do not use the existing export_project example as a faithful production renderer. Reject missing capabilities, not silently degrade. Never execute a user-supplied shell command or arbitrary shader/model without a defined trust policy.

The local manifest script only hashes explicitly supplied files under one root. It does not parse project files, discover dependencies, copy assets, upload, or create a job. Example using synthetic data:
`python scripts/cloud/manifest.py --root ./fixture --output ./manifest.json project.json footage/a.mp4`
Python 3.10+ recommended (Windows junction detection requires 3.12+). Manifest contains relative filenames which may still be confidential. Do not publish actual customer manifests. Reject reparse points in production with platform-specific checks; the prototype is not race-proof against concurrent malicious mutation. Verify size and SHA-256 again on ingest, cap bytes/files, and validate relative names with strict platform rules. Never trust extension or client hash for authorization.

## Proposed API, not implemented
- POST /v1/quotes: manifest totals and output parameters; returns provider, currency, price estimate, max spend, expiration and transfer estimate. No provisioning.
- POST /v1/jobs: authenticated, explicit approval of quote and consent for named provider, idempotency key; returns job id and scoped upload grants for missing content hashes.
- PUT scoped asset URL: resumable chunks; server checks content digest/length before readiness. Dedup only within authorized tenant; do not expose existence across tenants.
- POST /v1/jobs/{id}/ready: validate full dependency set and frozen render plan. Reject unsupported project schema or unsafe paths.
- GET /v1/jobs/{id}: bounded progress (stage, frames, total, heartbeat, elapsed, errors, cost incurred); no local paths or secrets in logs.
- POST /v1/jobs/{id}/cancel: idempotent; release resources, stop billing and clean partial files.
- GET scoped output URL: short-lived, download verifies checksum; explicit deletion and retention deadline.

State machine: quoted -> awaiting_approval -> uploading -> validating -> queued -> running -> verifying -> completed. Terminal failed/canceled/expired. Transitions persisted; lease and heartbeat recover abandoned worker, retry bounded, attempts never double-charge beyond approved cap. Terminal job reaps compute and temporary storage independently. Cancel must race safely with completion. No worker may provision further resources.

## Worker constraints
Dedicated sandbox/container or isolated trusted desktop, unprivileged, egress denied by default, input read-only, output separate; no shell injection, no host path escapes, no arbitrary network fetches. Store API tokens in secret manager, scoped to tenant and task. TLS/auth even over LAN; no open public port. Size/time/disk/CPU/GPU quotas; bounded queue; kill/reap process tree on cancel or timeout. GPU driver and encoder capability probe, verify software fallback explicitly. Never set a customer project public. Encrypt temporary storage/transfers and delete according to agreed retention. Use synthetic assets until the user approves customer-data processing.

## Proof of concept stages
1. Run manifest unit tests with synthetic assets. Add actual project dependency extraction and frozen versioned request; tests for fonts, nested comps, overlays, missing files and path relocation.
2. Headless local runner using production request assembly; JSON-lines progress and cancellation; output staged then ffprobe/quality checks; compare GUI export on same hardware.
3. LAN worker on a second machine, authenticated upload, lease, digest and cleanup; measure transfer plus total render time, not encode alone.
4. Provider adapter only after cost/terms/privacy check; compare an owned desktop, CPU VM and GPU instance using synthetic fixture. Provision only after explicit user approval of amount. Hard wall-time limit, budget ceiling, idle shutdown, alerts and billing reconciliation. No free-tier abuse; GitHub Actions is for builds/tests, not commercial render farming.
5. Integrate UI quote/local/cloud choices after parity, reliability and security tests. Confirm ability to cancel and cost after network failure.

## Acceptance tests
Identical output settings and no unexpected frames; audio sync within one frame target; compare visual fidelity with baseline. Reject missing asset, invalid digest, path escape, oversized payload, duplicate job, expired grant, foreign tenant, unsupported effect, malformed manifest, invalid transition, and exceeded quote. Crash worker mid-render, cancel mid-upload, simulate lost heartbeat, provider shutdown failure and resume; confirm no residual charge or data retention. Report limitations and actual measured costs.
