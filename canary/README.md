# Compatibility Canary

For the Windows integration candidate, explicit platform skips and remaining
qualification work, see [Windows integration](windows-integration.md).

The nan-harness compatibility canary tests all 19 supported CLI harnesses on
GitHub-hosted native runners without adding commands to the public `nanh`
binary. Daily checks refresh compatibility evidence for published binaries;
the separate release gate qualifies new releases.

GitHub Actions provides modular CLI checks and protected live provider probes.
Each new draft release automatically dispatches verification of its exact
signed Linux/macOS ARM64 and Windows x64 assets. Publication remains a separate,
explicit operation after all 55 supported live cells pass; Windows Prime Agent
and FX are skipped because no official Windows distribution is available.
Historical 30-, 43-, 46- and 49-cell evidence remains valid only for recommending an already
published stable release with its complete, bound publication receipt. It cannot
qualify a new publication. The Tart procedures below remain recovery references.

Deterministic compatibility covers installation, launch, provider traffic,
process cleanup, sentinel behavior, and one representative tool round-trip.
The complete native tool inventory is observed for maintenance but does not
block compatibility when those functional contracts pass.

MiMo's deterministic tool contracts also cover `config mimo`: configure, status,
refresh with credential rotation, and removal preserving existing settings and
credentials. A direct `mimo` process uses the persisted catalog and credential
for read/write/edit, shell, file discovery, a subagent, and a search MCP round-trip
against local fixtures. Failure of this `native-configuration` check fails
conformance in daily and release cells. Published assets acquire this check only
when they include the updated canary binary; daily never substitutes a source build.
Windows MiMo marker commands use the required Python runtime, preserving exact
file contents under its native PowerShell frontend without depending on Git's
optional `printf.exe`. This fixture change also requires updated canary assets.

Codex deterministic conformance also runs the native client against a local
scripted provider with both `qwen3.8-flash` and `deepseek-v4-flash`. Each check
starts with a disabled-reasoning preference, resumes the session, switches to
`qwen3.6`, and switches back. It verifies the provider receives compatible
controls and the original configuration survives. A missing or failed model
check cannot qualify a Codex cell. These checks require a canary asset that
contains them; older assets cannot supply this evidence. The live Codex cell
also runs a tool round-trip with each of those models and with `gpt-6.1-terra`,
the GPT model served through NaN's Responses API, using a 32,000-token session
limit per additional model. A provider HTTP 402 is accepted for an additional
model as quota unavailable and recorded separately; it does not claim that model
completed its live tool check. Other failures still fail the cell. The primary
model must complete its tool check and report usage. Its failure stage identifies
the affected model without publishing the prompt, provider output or credentials.
The selected model is not run twice when it is one of the three. Codex evidence
is `codex-always-on-models-v3-<qwen>-<deepseek>-<gpt>`, where each status is
`ok` or `quota`.

The live Claude Code and OpenCode cells on Linux and macOS add one tool
round-trip with `gpt-6.1-terra` through the same bounded session limit and the
same quota rule. These checks prove the Anthropic Messages bridge and the chat
pass-through gateway reach the Responses model. Their marker evidence is
`extra-gpt-terra-ok` or `extra-gpt-terra-quota`. A failure at stage
`extra-gpt-terra` (or `codex-gpt-terra` for Codex) closes that cell. The
PowerShell probe does not yet run the GPT check, so Windows cells do not prove
it. No cell is added or removed: the 55-cell count is unchanged, and the added
cost is one bounded GPT tool round-trip per Linux and macOS Codex, Claude Code
and OpenCode live cell, six per gate run and six per daily run.

Hermes resolution binds the official release tag to an immutable commit. Older
date-tagged releases use their `pyproject.toml` product version; current releases
use a stable SemVer tag because their packaging version is the `0.0.0` placeholder.
Both native installers receive the frozen commit without the removed
`ForceCommit` option. Placeholder versions never count as current feed evidence.
Conformance borrows only installed dependency directories from the Hermes home;
credentials and user configuration stay outside the isolated test home. Managed
launches copy PM facts into the overlay so upstream still recognizes the original
dependency owner and keeps shared launchers valid after overlay cleanup. These
runtime changes require updated release binaries before daily can exercise them.

ZCode freezes the official `zai-org/ZCode` main commit and reads the agent
version from `apps/zcode-cli/package.json` at that commit. It never uses the
desktop product version. Every daily run rechecks the source commit, even when
the agent semver is unchanged. The same commit is used on all three platforms.
Its clean installer builds in the cell with the declared Node and pnpm versions;
no global tools or user configuration are changed. Deterministic coverage runs
source/protocol contracts, native tools, sessions, the TUI, managed and native
configuration lifecycles, and private search before the real-provider tool probe.
Releases whose embedded registry lacks a harness report `unavailable-in-release`;
those entries do not count as passing evidence and are never published to the feed.
New release publication requires the complete 55-cell matrix. Existing 30-, 43-, 46-
and 49-cell publication receipts remain usable only for recommendation of their
already published release.

Mistral Vibe's pinned conformance also runs `config vibe` against a local scripted
provider: a direct `vibe` process reads the persisted `config.toml` catalog and the
`.env` credential, while configure, rotation and removal keep the user's other
providers, models, MCP servers and `.env` lines. This pinned check is not part of
the published-binary conformance report.

| Trigger | Platforms | Coverage |
| --- | --- | --- |
| Daily hosted | Linux/macOS ARM64 and Windows x64 | Pending upstream versions: clean install, doctor, deterministic conformance and live `qwen4-35b-a3b`; partial feed publication by harness |
| Hosted release gate | Linux/macOS ARM64 and Windows x64 | Automatic draft verification of 55 supported live cells; publication remains explicit |

Compatibility evidence is release-scoped, with CLI schema v2 and unified CLI /
Desktop schema v3 assets. Daily publication requires every supported native
platform to pass for the same upstream version and exact nan-harness release.
Release-gate publication remains all-or-nothing for its full matrix.

## Desktop maintenance

Desktop has its own [daily planner and weekly qualification](desktop-check.md).
The daily workflow runs at 06:23 Europe/Madrid, selects only supported current
versions lacking valid evidence, and marks unknown upstream bytes for adapter
review. Monday's full qualification rechecks the twelve pinned cells. Pen is
excluded. Neither workflow publishes the compatibility feed. The daily planner
reads Zed and Hermes GitHub metadata through the authenticated metadata-only
freezer, avoiding anonymous runner API limits. The checker and vendor installers
never receive GitHub or provider credentials. Failure to resolve one publisher
preserves independently resolved entries; new upstream versions still require
adapter review and cannot replace pinned release inputs.

The release gate additionally qualifies the exact attested release binaries in
all twelve Desktop cells. Test hooks ship in the binary but require explicit
hosted activation and disposable profiles. The aggregate binds every tested
binary hash to the release tag and commit. These deterministic Desktop probes
complement the existing 55-cell live CLI gate; both must pass before publication.

Claude macOS input qualification retains its original composer and absolute
deadline after the single paste. Only an exactly captured Accessibility
`CannotComplete` read may settle through further passive queries, bracketed by
the existing held-window checks. A later sample must fully prove the same
control, PID, role, bounds, focus and exact value before any next action. Hard or
mixed errors, observed identity changes and expired budgets remain terminal;
no focus, clipboard, paste, copy or Send action is replayed. Failed focus reads
can retain a closed optional query site/error in `inputValueRejection`, without
control values, paths or native error messages. This checker behavior does not
change the installed application or the immutable CLI under qualification.

## Daily hosted compatibility

`.github/workflows/harness-canary.yml` runs at 05:00 `Europe/Madrid`, including
daylight-saving changes. GitHub may delay scheduled execution. It replaces the
source/main detector, whose reports never updated the feed.

The workflow selects the stable release named by the `available` feed and the
GitHub-recommended `latest` release, deduplicating equal tags. It verifies unique
tags, exact commits, signed checksums and all six native CLI/canary assets.
Missing or invalid assets leave that release pending; they do not certify a
replacement built from `main` or block an independently usable release.

Official upstream versions are frozen before native cells run. Only versions
newer than each release's live evidence, or missing that evidence, are tested.
The shared daily/release resolver shares three total attempts per URL across
HTTP 429 responses and connection/body read timeouts. A timeout starts a fresh
bounded response after one or two seconds; partial metadata is discarded.
Validation failures and other transport failures are not retried. For HTTP 429,
it honors `Retry-After` and exhausted GitHub rate-limit reset times;
without those headers it waits 60, then 120 seconds. A requested wait above
120 seconds or an invalid cooldown fails without retrying early. Exhausted
retries retain the sanitized failure and never substitute a version.
Unresolved metadata and failed cells are retried on the next daily run. Each
harness must pass installation, diagnosis, deterministic conformance and live
`qwen4-35b-a3b` on Linux, macOS and Windows; Prime Agent and FX remain unavailable on
Windows. At most three cells run concurrently. Desktop apps are not selected.

The aggregator binds reports to the run attempt, trusted workflow, exact release
binary, platform and frozen version. Missing or failing cells hold back only
their harness. Invalid provenance rejects the affected release batch. Successful
independent results update both `compatibility.json` and `compatibility-v3.json`;
other CLI entries, Desktop evidence and historical releases are preserved. The
workflow reports failure after publishing independent successes when any work
remains pending. Reports and the per-harness summary are retained for 30 days;
raw child output and credentials are never uploaded.

Before conformance and live probes, each cell stages the exact selected release
binary privately as `nan-harness` (`nan-harness.exe` on Windows) and places it
first on `PATH`. This matches the installer command used by native MCP clients.
The helper's SHA-256 must match the selected binary at every stage; stale helpers
and linked destinations fail before launching a probe. No host installation is
used as a substitute.

Failed deterministic checks retain closed source, process, report or scenario
diagnostics and the actual attempt count. These observations remain retryable
infrastructure blocks until a typed compatibility mismatch is proved; matching
fingerprints alone do not establish a shared root cause across platforms.

Manual dispatch defaults to `verification_only=true`. Set `force=true` to
reverify current versions, including those already certified. A verification-only
run generates candidates without remote writes, including during backup recovery.
Scheduled runs publish automatically. All runs share the release-channel
concurrency group with release publication and recommendation.

Before enabling the schedule, configure `compatibility-live` and
`compatibility-publication` environments with deployment branch policies allowing
only the repository's default branch and no per-run reviewer requirement. Store
the existing provider credential as `NAN_API_KEY` in `compatibility-live` through
the normal secret-management channel. The live job has read-only GitHub access;
only the publisher has `contents: write` and it receives no provider credential.
Do not weaken the separate release-publication environment to enable daily runs.

For rollout, run a manual verification-only pass first, inspect its summary,
then dispatch with `verification_only=false` and inspect both remote feed assets.
No new nan-harness release is needed to distribute refreshed evidence.

Safe reports follow
[`crates/nan-harness-canary/resources/canary-report.schema.json`](../crates/nan-harness-canary/resources/canary-report.schema.json).
They include versions, digests, bounded check outcomes, durations, and a stable
failure fingerprint. They exclude credentials, prompts, responses, tool
payloads, command output, and local paths. Raw output is retained only in
private local logs when explicitly requested.

### MiMo live evidence observation

Hosted live qualification on Linux/macOS accepts a narrowly versioned alternative
for official MiMo 0.1.16 and 0.1.17 when its stdout is whitespace-only. The unchanged
`nanh mimo ... run --format json` command must exit successfully once. Before
cleanup, a read-only snapshot must bind the fresh owned profile's sole principal
user to the exact submitted prompt. Every principal assistant and tool must be
completed without errors, a native `read` of this probe's exact target must
contain its private marker, and the final `stop` answer must contain both the
read marker and completion marker. Foreign/ambiguous sessions, incomplete turns,
failed tools, bridge sentinels and missing or invalid stores fail closed. Usage,
stderr summary and workspace cleanup remain mandatory. There are no additional
provider requests, replay or timeout changes. Missing console tool evidence and
unverified native sessions produce separate closed failure codes.

This qualifies NaN routing and task execution, not MiMo's headless output delivery.
The existing report's `live-tool.detail` retains the fixed limitation and the job
emits a warning whenever native-session evidence replaces empty stdout. Other
versions, nonempty stdout and Windows retain the console-evidence checks. No
MiMo installation, binary or source is modified. Old failed receipts remain
failed; the changed policy requires a fresh complete release gate run.

The manual `mimo-live-diagnostic.yml` workflow isolates the Linux ARM64 MiMo
live probe against the exact attested v0.1.31 draft binaries. It requires one upstream
live approval and uses the separate main-only workers environment. It preserves
the canonical install, live command, timeout, single attempt and assertions.
The observer uses the same version-bound acceptance policy as the release gate;
enabling observation cannot change the verdict. It projects bounded JSON event counts, marker predicates and
usage status before ephemeral capture cleanup. It also reads only the fresh
owned session database, binding its sole principal user turn to MiMo 0.1.17's
exact quoting and empty non-TTY stdin representation of the private prompt.
Other persisted input remains unbound. Bounded principal-turn, tool-state and error-family counts plus
final-answer marker predicates distinguish persisted execution from event
output; they never replace the live assertions. Database reads use read-only
mode and reject unbound profiles, overrides, ambiguous turns and oversized
records. It retains no response text, tool arguments, identifiers or paths.
Missing or invalid observations remain
unproven; they cannot change the probe verdict. The diagnostic artifact and
public release provenance are not release qualification receipts. This directed
observer deliberately keeps its original stdout-only verdict even though the
normal hosted gate now admits the versioned native-session alternative above.

### Canonical MiMo conformance observation

The manual Native Windows CLI diagnostic accepts
`mode=mimo-conformance-observation` with `harnesses=mimo-code` and all four
immutable release asset inputs. It verifies the checksum attestation and both
released binaries, freezes official metadata, and requires MiMo `0.1.16`.
It uses the release gate's Windows runner, Bash entry point, hosted runtime,
suite/cell directory layout, installer and conformance driver. It has no live
credential, protected environment or publication authority.

The collector preserves the original conformance attempt limit and private
process custody. Before each private report is removed, it projects only the
closed scenario statuses and the `contract` and `native-configuration` check
statuses and durations. Executable resolution is recorded as closed location
classes without paths. The artifact contains only that validated diagnostic
envelope and public release provenance; it cannot qualify a release. The
separate `mimo-inventory-observation` mode observes inventory output and does
not diagnose either functional tool check.

Use `mode=mimo-marker-proof` with `harnesses=mimo-code` and no release asset
inputs to run only the bounded native PowerShell marker regression. It builds
the source test and does not install a harness or produce qualification evidence.

### OMP usage incident comparison

The manual Native Windows CLI diagnostic workflow accepts
`omp_usage_comparison=true` for the 2026-09-26 usage incident. This runs four
isolated cells: OMP 18.3.1 and 18.3.2 against the signed v0.1.11 Windows assets
and against binaries built from the dispatch SHA. It ignores the normal batch
selection inputs, uses qwen3.6, makes one attempt per pair, and never publishes
compatibility evidence. The candidate is identified by its source and binary
hashes, not treated as release evidence. The `canary-live` environment's branch
policy must authorize the dispatch ref; do not bypass it with a release tag.

The artifacts contain only provenance and sanitized cell reports. Usage failures
distinguish missing/unreadable evidence, malformed JSON, an invalid schema,
not-observed usage and unsupported usage. All remain failures. A later passing
run does not establish the cause of the original incident.

## Operations

This runbook configures and operates the compatibility canary host.
It does not change the public `nanh` command surface.

## Prerequisites

- Apple Silicon Mac running macOS 13 or newer.
- At least 100 GB free before downloading Linux and macOS base images; the
  preflight requires 50 GB once both images are already cached.
- Homebrew, Rustup, GitHub CLI with `gh attestation verify` support, Tart,
  OpenSSH, `sshpass`, and `perl` (a macOS base tool, used only to take the
  publication host lock; see [Publication host boundary](#publication-host-boundary)).
- GitHub CLI authenticated with release, issue, and contents access to this
  repository.
- A current GitHub CLI that can verify `SHA256SUMS` attestations from the fully
  qualified workflow identity `DavidLMS/nan-harness/.github/workflows/release.yml`
  for `refs/tags/<tag>`; the canary rejects unverified or mismatched assets.
- The existing `NAN_API_KEY` exported in the interactive setup shell. This is
  the only NAN API key used by the canary.
- An unlocked login Keychain whenever launchd starts a VM.

Install Tart and the SSH password helper with the currently supported Homebrew
formulae, then verify the exact commands before enabling launchd:

```sh
brew install cirruslabs/cli/tart
brew install cirruslabs/cli/sshpass
tart --version
sshpass -V
gh auth status
gh attestation verify --help
```

## Bootstrap

The provider permits one API key. Export the existing value; do not generate a
second credential:

```sh
export NAN_API_KEY='<existing-key>'
cargo run --locked -p nan-harness-canary -- setup
```

`setup` performs a real authenticated model discovery, requires `qwen4-35b-a3b`,
checks the host tools, and copies the same API key into the
`dev.nan-harness.canary` Keychain service for launchd. The item trusts only
`/usr/bin/security`, so rebuilding the Rust runner does not trigger an access
prompt. The value is sent to Keychain through stdin and is never printed or
placed in a process argument.

The key is read only by the Mac host and injected into an in-memory live-step
environment. It must never be copied into a report, VM image, command output,
private log, GitHub artifact, issue, or notification.

To validate without changing Keychain:

```sh
cargo run --locked -p nan-harness-canary -- setup --check-only
```

Optional private ntfy setup:

```sh
export NAN_CANARY_NTFY_TOKEN='<write-only-token>'
export NAN_CANARY_NTFY_URL='https://ntfy.example.com/nan-harness-canary'
cargo run --locked -p nan-harness-canary -- setup \
  --ntfy-url "$NAN_CANARY_NTFY_URL"
```

The URL is stored in each launchd job. The token remains in Keychain under the
separate `NTFY_TOKEN` account.

## Legacy local Tart operations (history and recovery)

The following Tart and launchd procedures are retained for historical evidence,
receipt recovery, and one-off diagnosis. The hosted replacement is validated
and local repo-owned launchd schedules are retired; these procedures are not
the release publication path and must not be re-enabled without explicit
operational review. The shared Tart binary remains installed because ownership
is not exclusive to this repository.

The retired Tart runner retains its pre-ZCode matrix. ZCode requires the hosted
CLI workflow, which freezes the upstream commit and stages its source installer
and contract probes. Adding its name to the Tart matrix alone would not provide
that coverage. Use the daily hosted workflow for current compatibility evidence.

Before installing schedules, run the automated Linux VM spike:

```sh
canary/host/spike-tart.sh
```

It clones a clean image, verifies SSH, records durations, resident memory, guest
memory, and Tart storage, then deletes the VM. The default `shared` network
avoids modifying root policy on the host and is compatible with unattended
launchd jobs. Cell contracts allow up to 30 minutes for an uncached image clone
but keep the VM boot timeout at five minutes, so a slow first download is not
misclassified as a boot regression.

Softnet is an explicit host-hardening option because it requires either SUID or
passwordless sudo for its privileged network setup. Configure that boundary
separately, verify it, then opt in for the spike and scheduled suites:

```sh
NAN_CANARY_NETWORK=softnet canary/host/spike-tart.sh
```

Also record:

- first image download duration and disk use;
- idle and peak memory;

Before enabling two execution lanes, run the parallel capacity spike twice:

```sh
canary/host/spike-parallel-tart.sh
canary/host/spike-parallel-tart.sh
```

Both runs must finish with two prepared VMs, memory-pressure level 1, and no
more than 1 GiB of additional swap. A failed spike keeps the default at one
lane; set `NAN_CANARY_MAX_PARALLEL_CELLS=2` only after both runs pass.

Then run one manual installation cell through `nan-harness-canary cell`. A cell
specification is TOML and references the matching release `nan-harness` and
`nan-harness-canary` assets plus the guest helper scripts. The runner clones the
image, starts it headlessly, mounts read-only input and writable output
directories, runs bounded steps over SSH, writes safe evidence, and destroys the
VM.

Daily, weekly, and release suites prepare one local base image per selected
platform, including the common guest bootstrap but no credentials or release
assets. Manual single-cell runs keep their direct path. Every cell is still
cloned from a clean image: cells on one platform remain sequential while the
Linux and macOS lanes may run concurrently. Preparation falls back to the
canonical image if the installed canary lacks the hidden capability or a
prepared base cannot be built. Set
`NAN_CANARY_MAX_PARALLEL_CELLS=1` for immediate serial rollback.

When `--private-log-dir` is set, raw step output is copied there for local
diagnosis. These logs can contain model or tool output: never upload them to
GitHub, attach them to issues, or send them through ntfy. Host runners use a
private umask so new state and diagnostic files are readable only by the canary
user.

DeepSeek `0.1.5-rc.2` installs use npm's `--before=2026-09-22T00:00:00Z`
registry cutoff. Its internal caret ranges otherwise select the incomplete
rc.3 publication, which requests an unpublished
`@deepseek-ai/dsh-client-ui-sidebar-documentpreview@^0.1.5-rc.3` and fails with
`ETARGET` before install scripts run. Only this exact version is bounded;
latest-version checks remain unrestricted. Reassess the workaround when adopting
a complete upstream release. The cutoff is not a lockfile and cannot protect
against registry removals. Installation success never substitutes for the
complete live release gate.

The single-cell wrapper downloads both matching ARM64 asset pairs and runs a
clean deterministic-plus-live probe for one harness. The central suite wrapper
requires the exact `v<nan-harness-version>` release tag and all four assets by
their canonical names, verifies private staged copies, and uses only those
copies for execution and publication. Manual runs are dry runs and never write
the compatibility feed:

```sh
canary/host/run-manual.sh claude-code linux
```

Re-run a failed cell with the exact same contract:

```sh
cargo run --locked -p nan-harness-canary -- reproduce \
  --spec /path/to/cell.toml \
  --report /path/to/failed-report.json \
  --output /path/to/reproduced-report.json
```

## Legacy Tart schedules (retired)

Check the host before installing schedules:

```sh
export NAN_CANARY_NTFY_URL='https://ntfy.example.com/nan-harness-canary'
canary/host/preflight.sh
```

Install the two user launch agents only after the Tart spike passes:

```sh
export NAN_CANARY_NTFY_URL='https://ntfy.example.com/nan-harness-canary'
canary/host/install-launchd.sh
```

The jobs are:

| Label | Schedule | Work |
| --- | --- | --- |
| `dev.nan-harness.canary-daily` | Monday-Saturday at 03:17 | All Linux clean installs, doctor checks, deterministic conformance, and two rotating live tool probes |
| `dev.nan-harness.canary-weekly` | Sunday at 04:17 | All Linux and macOS deterministic plus live tool probes |

There is no scheduled release poller. A release gate runs only after an
operator explicitly names a draft tag.

Remove the jobs without deleting history:

```sh
canary/host/uninstall-launchd.sh
```

Logs and state default to:

```text
~/Library/Application Support/nan-harness-canary
```

Set `NAN_CANARY_STATE_DIR` before installing launchd to use a different
location.

## Manual suites

### Hosted ARM64 CLI selection

The registered `Hosted ARM64 CLI compatibility` workflow is a manual-only,
synthetic entry point for migrating the Tart CLI matrix to GitHub-hosted Linux
and macOS ARM64 runners. Its OS choice is `linux`, `macos`, or `both`, and its
harness input is `all` or a comma-separated subset of the 19 CLI harness
identifiers; Windows, desktop identifiers, empty selections, and duplicates
are rejected before a native runner is reserved. Select `deterministic` for
installation and conformance without a provider key, or `live` to run the
explicitly selected real-provider probe with the protected `NAN_API_KEY`
environment secret; live cells verify the secret is present before building,
and installation/deterministic steps never receive it.

Manual examples (the workflow dispatch UI supplies the source checkout):

```text
platforms=linux  harnesses=all  mode=deterministic
platforms=both   harnesses=codex,claude-code  mode=live
```

Each OS/harness cell is independent and uses the selected checkout's explicit
40-character commit identity (a branch or tag is not accepted). Live mode is
restricted to explicit manual dispatch and has no reusable-call, schedule,
publication, or cutover behavior. The retired daily and weekly Tart procedures
remain recovery references only; the daily hosted workflow owns scheduled feed
refreshes.

### Hosted release gate and publication

The [hosted release gate](../.github/workflows/release-gate.yml) runs automatically
from the default branch after `release.yml` creates a draft. This automatic run
uses live inference with `verification_only=true`: it never publishes the draft.
It can also be dispatched from the default branch with these exact inputs:

```text
tag=vX.Y.Z  tag_commit=<40 lowercase hex>  model=<bounded identifier>
mode=live  verification_only=true|false
```

It requires a draft for publication; verification-only mode also accepts an
already published stable release. It resolves the tag to the exact supplied
commit, verifies the signed `SHA256SUMS` and six canonical assets, and runs
55 unique CLI cells: 19 Linux ARM64, 19 macOS ARM64 and 17 Windows x64.
Prime Agent and FX are explicitly unavailable on Windows and are not counted
as passes. The workflow checks out only immutable `GITHUB_SHA` trusted-branch
code and never executes tag-controlled workflow code. One `canary-live` approval gates the complete live matrix. Its review job
checks out no code and does not materialize the provider credential. Live
workers obtain `NAN_API_KEY` from the separate `canary-live-workers` environment,
restricted to `main`, only after the approval succeeds. Testing jobs use
`deployment: false` to avoid deployment-history noise. Keep the legacy
`canary-live` reviewers and credentials protected for old workflow refs/reruns;
provision the workers key directly through trusted secret settings. The separate
`release-publication` environment retains its own required review before
publication. This documentation does not configure these environments.

The default `verification_only=true` mode is safe for testing and produces
verification evidence without publishing. Publication is allowed only for a
live run with `verification_only=false`, after the full 55-cell pass and
provenance handoff succeed. The publisher makes the release public and
non-latest, updates the compatibility and available-release feeds, and retains
durable evidence/receipts; a deterministic run never satisfies the live release
criterion.

There are no scheduled GitHub release jobs. The existing granular hosted CLI
workflow remains available for selected synthetic/deterministic or live cells;
it is not a release publication gate.

When a published release should become recommended, dispatch the separate
[recommendation workflow](../.github/workflows/recommend-release.yml) from the
default branch with `tag` and `tag_commit`. It recovers the original gate
identity from durable release evidence and receipts, revalidates the exact tag,
assets, attestation, and feed state, then explicitly moves `latest`; it does not
rebuild anything.

The hosted replacement was validated on main by run
[34830826982](https://github.com/DavidLMS/nan-harness/actions/runs/34830826982)
with 30/30 live ARM64 cells and aggregate evidence passing. Local repo-owned
launchd schedules were retired on 2026-09-14; see the
[retirement record](../docs/canary-tart-retirement-2026-09-14.md). No release
was published by that verification-only run.

The existing evidence record remains unchanged: the current CLI validation is
30/30 real live cells (15/15 per platform), while the historical deterministic
30/30 record remains separate. The Aider completion-marker intermittency and
its bounded diagnostic remain part of that evidence; a later pass does not
erase the earlier failure or prove its cause without a new exact-source run.

### Legacy host schedules and release commands (recovery only)

Retain the following procedures for historical evidence and recovery only.
They are not required to publish a release through the hosted replacement; do
not install the launchd schedules or run the legacy release gate or
recommendation command as part of normal post-cutover operations.

Run scheduled verification and publication:

```sh
canary/host/run-scheduled.sh daily
canary/host/run-scheduled.sh weekly
```

Scheduled wrappers pass `--publish-feed`; direct `run-suite.sh` and
`run-manual.sh` invocations do not. To publish a manually prepared suite, pass
`--publish-feed` explicitly to `run-suite.sh` after reviewing its safe reports.
The publication boundary requires an executable report validator and runs its
complete `validate-report` command for every report before applying policy
checks.
Every feed write takes an owner-aware crash-recoverable host lock, validates
non-empty JSON at its own schema, preserves every prior release record, stages a
uniquely named candidate, keeps a separate validated backup asset, and verifies
or restores the stable replacement. The publisher writes two assets under that
one lock: the legacy CLI-only `compatibility.json` first, then the unified
`compatibility-v3.json`, which also carries Desktop evidence. An interrupted run
with a missing stable asset restores that backup before continuing.
The [compatibility feed reference](compatibility-feed.md) describes both
schemas and what published evidence may change. After the
stable asset is verified, the publisher removes staged candidates and retains
the three newest backups. Cleanup failures do not invalidate a verified feed
and are retried by the next successful publication.

#### Archived local draft gate (recovery only)

```sh
canary/host/run-release-gate.sh --tag vX.Y.Z # legacy recovery only
canary/host/run-release-gate.sh --tag vX.Y.Z --repo owner/name
canary/host/run-release-gate.sh --tag vX.Y.Z --force
```

The gate refuses an omitted tag, a missing release, or a release that is not a
draft. It runs the orchestration committed in that tag from a temporary detached
worktree and records an atomic per-tag receipt for asset verification, suite
success, compatibility feed publication, release publication, and
available-release feed publication. A retry resumes after the last completed
phase, but revalidates the tag and signed assets first.

A rerun repairs a run that stopped between phases, but it does not repair a
lost receipt for a release that is already public: the gate refuses a
non-draft release with no recorded preceding phase rather than republishing
blind. Recovering the available-release feed for such a release is
`publish-available-release.sh`'s job; anything else is a deliberate maintainer
decision.

Only a real suite failure starts the six-hour cooldown. Download, checksum,
attestation, feed, or publication failures can be retried immediately after
correction. Use `--force` only to bypass a suite cooldown after correcting its
cause.

Historically, a fully green local gate published the release-scoped compatibility feed, published
the draft as a public release that is explicitly **not** latest, and copies that
tag's attested `update-manifest.json` into the standing `available` release.
That feed is what an explicit `nan-harness update` reads, so a validated release
is installable on request as soon as the gate finishes.

The gate never recommends. GitHub's `latest` release stays the recommended one,
which is what startup discovery, both installers, and older clients follow.
#### Archived local recommendation (recovery only)

```sh
canary/host/recommend-release.sh --tag vX.Y.Z # legacy recovery only
canary/host/recommend-release.sh --tag vX.Y.Z --repository owner/name
```

It mutates nothing until it has the complete evidence for that exact release:
a finished gate receipt for this repository, tag and commit; a remote tag that
still resolves to the commit the gate validated; a public, non-draft,
non-prerelease release carrying its metadata assets; and a checksum manifest
that still hashes to the digest the gate recorded and still passes
`gh attestation verify`. An unchanged checksum document is only a list of
expectations, so the release's contents are proven too: every asset that
document names is downloaded and hashed, and so is every installable artifact
the `update-manifest.json` clients read points at, which must belong to this
exact tag. A replaced or deleted manifest or binary is refused before `latest`
moves. It also refuses any recommendation that would move
`latest` backwards, records a per-tag receipt under `recommendations/`, and is a
no-op once the tag is already recommended. A prerelease tag is published but
never enters the available-release feed.

### Available-release feed layout

The standing `available` prerelease holds one immutable
`update-manifest-<version>.json` per published stable release plus the
`update-manifest.json` clients read. That pointer is derived: it must always
carry the contents of the highest recorded version. Every publication recomputes
it and repairs it, so a crash or a failed upload between deleting and
re-uploading the pointer — which is what `gh release upload --clobber` does — is
recovered by the next run rather than leaving the feed without a manifest. An
older, out-of-order gate run records its own release and leaves a newer pointer
untouched.

### Publication host boundary

`canary/host/host-lock.sh` gives every publication writer one exclusive lock per
resource, held by the kernel through `flock(2)` on a descriptor the script keeps
open: the release-channel lock of one repository, taken by the release gate
(across publishing the release and updating the feed) and by
`recommend-release.sh`, and the compatibility feed lock taken by
`publish-compatibility.sh`. Every channel read that gates a mutation happens
inside the lock, and only a confirmed `404` is read as absence: an uncertain
answer aborts without mutating.

Because the kernel owns the exclusion there is no owner document to consult, no
staleness window, and no reclamation step, so recovery can never retire a
replacement live owner. A writer that dies releases its lock automatically, once
the last short-lived `gh` or `jq` child that inherited the descriptor is gone —
never earlier. The feed publisher the gate invokes inherits that descriptor and
re-enters the gate's own transaction; no environment variable grants ownership.

This lock is **local legacy recovery state**. It serializes the supported writers on the single macOS
publication host and provides no cross-host atomicity. A lock whose note records
another host is refused rather than reclaimed, so the boundary fails closed, but
a writer on another machine — or a manual `gh release edit` — is outside the
protocol. Publish and recommend only from the supported host.

The lock is a regular file. A `compatibility-feed.lock` **directory** left behind
by the previous protocol is reported explicitly; delete it once while no
publication is running. `NAN_CANARY_LOCK_STALE_SECONDS` no longer exists: there
is nothing to time out.

`preflight.sh` requires `perl`, a macOS base tool, because `flock(2)` and
`fstat(2)` on an open descriptor cannot be called from bash alone.

## Expected duration and retention

| Operation | Cached duration | Global budget | Purpose |
| --- | --- | --- | --- |
| Manual cell | 2-5 minutes | 60 minutes | Reproduce one harness/platform without publication |
| Daily | 20-30 minutes | 60 minutes | Detect Linux installation and deterministic regressions every non-Sunday day |
| Weekly | 45-60 minutes (20-30 with a validated two-lane host) | 120 minutes | Verify every harness live on Linux and macOS |
| Hosted release gate | Hosted Linux/macOS ARM64 and Windows x64 matrix | 180 minutes per cell | Automatically verify each draft with the exact 55-cell live matrix; publication remains explicit |
| Legacy local release gate | 45-60 minutes (20-30 with a validated two-lane host) | 120 minutes | Historical Tart release evidence and recovery only |

The first uncached Tart image can add up to 30 minutes per platform. A suite
runs one VM by default and at most two after the capacity gate: cells remain
sequential within each platform lane and the lanes share one suite deadline.
Scheduled jobs wait up to two hours for the host suite lock; manual and release
commands return temporary-failure status 75 when another suite owns it. The
execution budget starts after acquiring the lock, and the suite passes its
remaining global budget into each cell.

`prune-state.sh` runs before scheduled and release operations. It removes
private execution artifacts after 30 days, complete safe run directories after
90 days, and retains the three newest release asset directories. A `KEEP` file
inside a run or asset directory exempts it from automatic removal.

After installing schedules, verify the complete host state without printing
credential values:

```sh
canary/host/preflight.sh --require-schedules
```

## Evidence and alerts

The report schema is strict and can be validated independently:

```sh
cargo run --locked -p nan-harness-canary -- \
  validate-report /path/to/report.json
```

The aggregator uses a stable cell identity and failure fingerprint:

```sh
cargo run --locked -p nan-harness-canary -- aggregate \
  --reports /path/to/reports \
  --state /path/to/aggregate-state.json \
  --summary /path/to/summary.json
```

Publication is attempted for every safe positive per-harness result before
aggregation and alerts. Cell or aggregation failures still fail the suite, but
they do not discard independent successful deterministic evidence. Reports and
alerts contain harness/version metadata, digests, bounded statuses, and stable
failure fingerprints only; prompts, responses, tool output, local paths, and
credentials are excluded. Private step logs stay on the Mac and must never be
uploaded or sent through notifications.

Alert transitions:

- first identical failure: stored as suspected, no public issue;
- second consecutive identical failure: private ntfy notification and one
  deterministic GitHub issue;
- later identical failures: state remains confirmed without duplicate issues;
- first success: recovery notification and issue closure.

Tool-inventory drift has an independent transition sequence. Its first
observation sends a private notification while compatibility evidence remains
publishable. A second identical observation opens a maintenance issue, later
identical observations do not duplicate it, and the first matching inventory
closes the issue. Tool names are retained only in private diagnostic logs; safe
reports and issues contain a fingerprint.

Every scheduled run that has a cell, publication, or aggregation failure also
sends one private run-failure notification. This is separate from the
per-cell transition above: an isolated harness failure does not open a public
issue, but it is still visible to the operator; successful independent
evidence is published when feed validation and publication succeed.

Do not attach guest logs to issues. Reproduce the cell locally when more detail
is required.

## UX diagnostics catalog

The same typed messages used by the CLI can be reviewed without forcing real
errors:

```sh
cargo run --locked -p nan-harness-canary -- ux --list
cargo run --locked -p nan-harness-canary -- ux \
  --html /tmp/nan-harness-ux/index.html
```

Setup requirements have no `NH-*` code and never offer telemetry. nan-harness failures
retain a code and use the configured consent-aware reporting path.

## Recovery

If Tart or the host is interrupted:

1. Check `tart list` for a `nan-harness-canary-*` VM.
2. Stop and delete only the stale canary VM.
3. Inspect the safe report and launchd log.
4. Run the exact failed cell manually.
5. Re-enable the launch agent only after the manual cell is green.

If GitHub authentication expires, re-authenticate `gh` interactively before
restarting release or scheduled jobs. Never place a GitHub token in a plist.


## Desktop qualification on the integration branch

The standalone Desktop checker and `desktop-check-suite.yml` remain an
integration-branch qualification path. See [Desktop checks](desktop-check.md)
for frozen app identities, branch versus exact-release launchers, deterministic
and live prerequisites, privacy boundaries and cleanup. Synthetic or OCR-backed
checks do not establish semantic/no-OCR qualification. These workflows do not
replace the current main CLI daily/release workflows or authorize feed writes.

Linux Desktop preparation uses command-scoped Noble repositories and fresh lists
under `/tmp`, preserving Ubuntu archive signature checks, the `_apt` sandbox and
the runner's system repository configuration. Each metadata acquisition has a
five-minute limit and `apt-get update --error-on=any`. If Canonical metadata
acquisition fails, the helper discards partial lists and tries the kernel.org
Ubuntu mirror with the same archive keyring. Installation runs once, only after
a complete update; a package configuration failure is never replayed. The same
helper covers the later sandbox and tracing prerequisites.

For repeated package DNS failures, `ubuntu-network-diagnostic.yml` compares
bounded resolution and HTTPS results for fixed public endpoints under the
runner, root and `_apt` identities. It retains only statuses/counts, without
changing DNS settings, dumping configuration or bypassing package verification.

Desktop Codex attachment failures retain a closed acquisition phase separately
from request validation and response verification. Native ownership, CDP connection,
recorded document identity and focus refusals remain failures; the diagnostic does
not authorize a retry or expose renderer content.

### Desktop semantic qualification retries

The hosted `deterministic-full` workflow allows at most three complete ephemeral
qualification attempts, with 5 and 10 second delays. The qualification runner
always uses the checker's deterministic mode: the scripted local provider answers
and NaN calls are disabled, so a replayed prompt never reaches a real provider.
Two closed retry bases exist:

- `no-submission`: native interaction failures (timeout, focus/window changes,
  occlusion, application exit, selector misses or unsupported actions) and the
  closed cases below prove that no prompt was dispatched. This is the strict
  policy a live session would need.
- `deterministic-replay`: any other blocked attempt, including semantic
  mismatches and `cleanup-failed`, because only the scripted provider saw the
  submission. Cancellation, instrumented diagnostics and attempts without three
  probe results are not replayed.

Either basis also requires validated clipboard and foreground restoration. When
application and global cleanup both passed, the next attempt starts directly.
Otherwise the runner first runs `nanh-desktop-check cleanup <run-id>` for the
reported run, with the same allowlisted session environment, and retries only if
that recovery succeeds; a failed recovery stops as before, so no attempt runs on
top of unproven state. Process cleanup exceptions, invalid evidence and identity
failures still stop immediately. A failure that reproduces on every attempt still
blocks the cell. Startup diagnostics remain single-attempt. Each retry creates a
new checker session and fact directory;
the frozen installation is reused and its identity rechecked. Claude Desktop on
Windows holds one foreground-timeout session across all attempts, because Windows
can refuse to change that setting again after the first one; the original value
is restored once, and the final receipt must prove it.

A blocked `window-changed` before probe launch also permits a fresh session.
The checker stops at that window guard, so its trailing blocked `not-run`
probes are eligible only after that exact interruption. Standalone unstarted
probes, post-launch blocked changes and cleanup failures remain terminal.

ChatGPT Desktop also reports a native interaction failure when the owned renderer
refuses the Retry admission guard before dispatching any input. The checker
requires the bound renderer, a valid closed refusal at the admission phase, and
explicitly unattempted retry and input submission. This permits another complete
session only after the normal cleanup checks; response mismatches, post-dispatch
uncertainty and missing ownership remain blocking. The refusal diagnostics are
retained, and no failed probe is promoted to a pass.

Hermes Windows also admits a blocked pre-launch retry for two closed cases:
a model-menu timeout with retained custody, or a replaced onboarding choice
before dispatch while the original document, cover, root and editor are still
verified. Before any onboarding click, the pinned Picker may switch from its key form to
its asynchronously loaded provider list, replacing the same ChooseLaterLink.
The readiness controller may reacquire that exact role/name up to three times
within the original deadline, only while the original document, cover, root and
editor remain owned. Each new handle must pass fresh stable-hit samples before
one click. If the cover itself re-renders, or the choice is briefly absent or
disabled before input, the controller restarts the whole onboarding proof from
the composer sample with fresh cover and choice handles. That restart shares
the same three-reacquisition budget and requires the original document, root
and editor. Persistent replacement, missing ownership proof and failed cleanup
remain terminal; the replacement observation cannot admit multiple unrelated
blocked probes. A menu click with an uncertain effect is never dispatched again.

During recovery, a whole turn-group replacement remains a refused action. When
the same observation proves the exact session URL and retained parent, viewport
and surface, plus the replacement group's containment, a refusal before any
Retry dispatch is classified as a selector failure. It can use the same bounded
cleaned-session retry policy; no replacement control is adopted. Missing boundary
proof and actual submitted-response mismatches remain terminal.

The `desktop-qualification-attempts-*` artifacts retain closed reductions of all
completed attempts, each with its closed `retry` decision, basis and cleanup
recovery. Private reports and native facts remain on the disposable runner. The
canonical qualification artifact always describes the final complete attempt;
passing probes from different attempts are never combined. Its `priorAttempts`
field and the job summary list each retried attempt's own outcome, cleanup and
probe reasons unchanged, so a pass after retries remains visible as flake
evidence.
