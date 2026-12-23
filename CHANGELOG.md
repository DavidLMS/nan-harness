# Changelog

All notable changes to nan-harness are documented in this file.

The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and the project uses [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

### Fixed

- Explicitly trust the disposable Cline live-probe workspace on Unix and Windows.
- Resolve Hermes stable release versions from their immutable release tags when
  upstream packaging metadata lags behind the installed runtime version.
- Report a Codex Desktop renderer page-set change before the qualification
  driver attaches as a window change, so the weekly Desktop qualification
  retries a cleaned session instead of recording a response mismatch.
- Seal owner-unreadable files that a Desktop app leaves in its managed profile
  by file identity and change time, so qualification cleanup no longer fails
  while any later change still preserves the profile.
- Re-acquire Hermes Desktop Send focus a bounded number of times before the
  qualification driver presses Enter, and report a Send that never holds focus
  before any provider request as a focus change rather than a response mismatch.
- Retry any blocked deterministic Desktop qualification attempt in a cleaned
  session, up to the configured attempts, once its cleanup is proven or the
  checker's own recovery succeeds. Earlier attempt reasons stay in the
  qualification report and summary; live submissions are never replayed.

## [0.1.40] - 2026-12-19

### Fixed

- Skip Claude external authentication scenarios only when a successful native
  inventory confirms that the upstream tool is no longer available.
- Explicitly trust disposable Cline conformance workspaces without changing
  trust settings for normal user sessions.

## [0.1.39] - 2026-12-11

### Added

- Add bundled profiles for Claude Opus 5.5, Sonnet 5.5 and Haiku 5.5, with 1M
  context, image input, and reasoning that can be turned off, and for GLM 5.4,
  with 1M context, image input, and low, high, and max reasoning levels.
- Add GPT 6.1 Sol, GPT 6.1 Terra and GPT 6 Astra profiles, with 1M context and
  image input. nan-harness serves them through its local gateway, which calls
  NaN's Responses API, so they are not available with `--no-chat-gateway`.

### Changed

- Stop offering GLM 5.2. NaN no longer lists the model, and its API rejects
  requests for it, so it is removed from model pickers and bundled profiles.

### Fixed

- Stop advertising image input for GLM 5.3. NaN accepts only text for this
  model, so its profile and Claude Code model picker no longer claim vision.
- Use the nearest supported reasoning level when a harness asks for one the
  model lacks, for example medium on GLM 5.4, instead of failing the request.
- Report Claude Code's built-in web search as unavailable when nan-harness does
  not manage search for the launch, for example because you use your own search
  integration. It no longer shows a misleading error about the selected model.
- Build Hermes Desktop for qualification with the dependency versions locked by
  its own revision, so an incompatible PyPI release cannot break the check.
- Check the Goose version served by its official install channel instead of
  GitHub's latest release, which can be published without CLI archives.
- Wait for Hermes Desktop to finish rebuilding a failed turn before the
  qualification check selects its Retry button.
- Skip the npm audit embedded in OpenCode during hosted checks. It could hold
  the harness for over a minute and exceed the check's time limit.

## [0.1.38] - 2026-12-04

### Changed

- Use `qwen4-35b-a3b` when no model is selected or remembered. Explicit and
  remembered selections are unchanged; `--model qwen3.6` keeps the old default.
- Run Claude Code's native Auto mode on `qwen4-35b-a3b` instead of `qwen3.6`.

### Fixed

- Recognize the larger Auto mode classifier token budgets of current Claude Code
  versions, so its safety checks run without reasoning and return a readable
  decision.

## [0.1.37] - 2026-12-04

### Added

- Add a Qwen4 35B A3B profile (`qwen4-35b-a3b`) with its 256K context, 64K
  output, vision, tools and on/off thinking switch.

### Changed

- Use `qwen4-35b-a3b` as the default model for live compatibility checks.

### Fixed

- Hold the Windows foreground timeout across Claude Desktop qualification
  attempts, so a retry no longer fails while preparing focus. A refused
  restoration also keeps reporting the first failing stage and error.

## [0.1.36] - 2026-12-04

### Fixed

- Restart Hermes Desktop's Windows onboarding proof when the first-run cover
  re-renders before its provider-skip click, instead of blocking the probe.
  No input is dispatched until fresh cover and choice handles pass their checks.

- Report the failing Windows foreground-setup stage and its numeric Windows
  error when a Claude Desktop qualification session cannot prepare focus.

- Launch Prime Agent 0.10.6 and later without the `--models` option, which
  upstream removed along with scoped models. Their model picker now lists every
  available provider; earlier 0.10 releases keep the NaN-only scope.

## [0.1.35] - 2026-11-28

### Fixed

- Keep managed Hermes 0.23.5 launches from treating the borrowed dependency
  environment as stale. Hermes no longer pauses the gateway for a dependency
  update or builds new environments inside the native Hermes installation.

## [0.1.34] - 2026-11-25

### Added

- Launch Mistral Vibe 3.1.4 or newer through NaN with `nanh vibe` (alias
  `mistral-vibe`), using OpenAI Chat Completions with private provider routing
  and live model discovery.
- Configure Mistral Vibe for direct use with `nanh config vibe` (alias
  `mistral-vibe`), including reversible provider, model and `active_model`
  entries merged into `config.toml` by name, a private `.env` credential,
  catalog refresh, search, and preservation of your other settings.

### Fixed

- Classify Claude Windows pre-submit deadline receipts as timeouts, and retain
  bounded runner failure phases without exposing private exception messages.

- Observe delayed Hermes Windows menu opening after a click timeout without
  replaying the action or relaxing document and control ownership checks.

- Retry a fully cleaned Desktop qualification session after a pre-launch focus
  change, without replaying input or accepting incomplete probes.

- Bound Windows Desktop MSIX inventory to the expected package names and allow
  the AppX service to start before registration, while refusing uncertain inventory.

## [0.1.33] - 2026-11-22

### Fixed

- Upgrade `url` to 2.5.9 to fix RUSTSEC-2026-0592, preventing stack exhaustion
  when resolving the origin of nested `blob:` URLs.

- Read Hermes 0.23.3 session ownership through its read-only persistence
  interface, preserving legacy history support and profile/provider checks.

- Authenticate daily Desktop GitHub metadata reads separately from the
  credential-free checker and installers, preserving per-publisher failures.

- Retry a fully cleaned Desktop qualification session after a pre-launch window
  change, including the probes the checker left unstarted after that guard.

- Settle Hermes Desktop's asynchronous Windows onboarding before clicking its
  provider-skip control. Reacquire only within the original owned surface and
  deadline, with fresh hit checks and no repeated input after dispatch.

## [0.1.32] - 2026-11-18

### Fixed

- Classify a verified ChatGPT Desktop retry admission refusal as a native
  interaction failure so the hosted gate can retry a fully cleaned session.
  Keep actual response mismatches and uncertain dispatched actions blocking.
- Verify MiMo 0.1.17 live tasks from the exact native session when headless
  stdout is empty, preserving strict tool, completion, usage and cleanup checks.
  Distinguish missing console evidence from an unverified native session.
- Reuse the installed Hermes package-manager runtime in managed profiles so
  native startup does not trigger a dependency update that fences chat sessions.
  Keep runtime selection private and retain the upstream update-fence diagnostic.

## [0.1.31] - 2026-11-17

### Added

- Add explicit Hy4 Flash and Qwen4 Max profiles with the context and output
  limits advertised by NaN's model API. Keep unverified vision and reasoning
  controls conservative and preserve credential-scoped model discovery.

### Fixed

- Accept both documented NaN disabled-reasoning encodings in Hermes conformance,
  including the `reasoning_effort: none` emitted by Hermes 0.23.2 custom routes.
  Retain closed diagnostics for missing or mismatched reasoning requests.

- Let transient pre-click Zed Linux accessibility queries settle within their
  existing deadline and retain the same native Retry identity across layout movement.

- Distinguish owned Hermes Windows menu readiness timeouts from isolation failures,
  verify ambiguous menu clicks without toggling twice, and retry cleaned startup
  timeouts in fresh sessions. Summarize failed probes and expected injected errors
  separately in Desktop qualification jobs.

- Install Hermes on Windows from a verified copy of its frozen Git installer,
  avoiding a redundant raw GitHub download. Retain closed HTTP failure codes
  for other Windows installer downloads.

- Retry hosted Desktop semantic qualification up to three times after native
  interaction failures with proven cleanup, retaining each closed attempt report.

- Retain closed cleanup diagnostics for hosted CLI cells without publishing
  process output or allowing retries after unproven cleanup.

- Recheck a vertically moving Claude Linux Copy control within the original
  response deadline, retaining full native proofs before any clipboard action.

## [0.1.30] - 2026-11-10

### Added

- Add bundled profiles for Kimi K3.1 Pro, Qwen 3.8 Max, DeepSeek V4-Pro (0813)
  and Hy4, with 1M context, model-specific output limits and image capabilities.
  Preserve provider reasoning defaults until per-level controls are qualified.

## [0.1.29] - 2026-11-02

### Fixed

- Restore managed search with ZCode 0.17.1 workspace MCP trust checks while
  preserving user settings and leaving unrelated workspace servers untrusted.

## [0.1.28] - 2026-10-29

### Fixed

- Preserve mandatory reasoning when coding harnesses request disabled reasoning,
  including Codex sessions using Qwen 3.8 Flash and DeepSeek V4 Flash.
- Report provider quota exhaustion separately in additional Codex live checks,
  while retaining the required primary tool and usage verification.
- Verify completed MiMo 0.1.16 live tasks from the exact isolated native session
  when stdout is empty, retaining its console-output limitation in canary reports
  without changing the installed harness or accepting incomplete task evidence.
- Keep Claude macOS qualification on the retained composer during precisely
  identified transient Accessibility reads, preserving the original deadline
  and single input action while retaining closed query-failure diagnostics.
- Discard a stale, temporary focus snapshot at Claude macOS Copy entry while
  preserving the held window, retained controls and original action deadline.
- Forward the fixed MiMo session-evidence advisory from validated reports to
  Actions while keeping private cell output suppressed.

## [0.1.27] - 2026-10-27

### Fixed

- Write Windows MiMo conformance markers through the required Python runtime,
  preserving its native PowerShell frontend without relying on optional Git utilities.
- Settle Hermes first-run onboarding before retaining the failed conversation
  used by Desktop qualification, preserving ownership and single-action checks.
- Retain bounded native input stages and source-bound hidden error categories
  during qualification without exposing private output or changing verdicts.

## [0.1.26] - 2026-10-27

### Fixed

- Count surviving Windows harness processes through their retained ownership
  Job during conformance diagnostics, excluding unrelated system processes.
- Bring the retained Codex Retry button into view before click verification
  during Desktop qualification, preserving ownership and single-action checks.
- Verify Codex's preloaded Spotlight palette stays closed and unfocused while
  Desktop qualification uses the retained main window.
- Reprove the same owned Codex auxiliary window when its avatar route commits
  between startup observations.
- Verify the native Hermes catalog menu transition directly during Windows
  qualification without waiting for unrelated page navigation.
- Allow one passive Hermes error subtree settlement within its retained Windows
  conversation before Retry, preserving native ownership and single-input checks.
- Isolate Windows Desktop probe artifacts so reused process IDs cannot collide
  with connection or renderer records from earlier probes.
- Keep the MiMo native-configuration canary compatible with deferred MCP dispatch
  in MiMo Code 0.1.16 while retaining the previous tool-discovery routes.
- Recognize the inspected Linux Codex fresh-profile home startup during Desktop
  qualification while retaining native ownership, document and composer proofs.
- Read Desktop launcher failure receipts after observing process exit so a
  just-completed diagnostic is retained in the failure snapshot.

## [0.1.25] - 2026-10-26

### Fixed

- Reap completed Windows harness Jobs without blocking after status polling,
  and verify that their owned descendants have exited before confirming cleanup.
- Reserve time for the Windows Claude post-action ownership checks within the
  original deadline, and retain the native action stage in closed diagnostics.
- Keep Hermes canonical-gateway conversations in a separate persistent NaN
  profile, supervise its foreground gateway through cleanup, and preserve
  continuation across fresh bridge endpoints without changing native user state.
- Fix the ZCode source compatibility probe's exit sequence when the TUI retains
  submitted input, and handle terminal EOF without skipping process-exit checks.
- Update TLS certificate validation and bundled roots to address
  RUSTSEC-2026-0382 and RUSTSEC-2026-0383.
- Update Tokio to address the AsyncFd I/O safety advisory RUSTSEC-2026-0386.

## [0.1.24] - 2026-10-15

### Added

- Include the OpenCode 2 support, Gentle Shell integration and cross-platform
  qualification prepared in the unpublished 0.1.23 draft.

### Fixed

- Release the OpenCode installation lock explicitly so a concurrent process
  launch cannot leave a completed installation temporarily locked.
- Install frozen Hermes releases from their official release branch when present,
  preserving the exact commit instead of requiring it to belong to `main`.

## [0.1.23] - 2026-10-15

### Added

- Support OpenCode 2 alongside OpenCode 1 with `--major`, the `opencode2` shortcut,
  remembered installation selection and separate managed npm installations.
- Run OpenCode 2 with a private server and native provider/model configuration;
  share transactional persistent key-file configuration across both generations.
- Add independent OpenCode 2 native conformance on Linux, macOS and Windows
  against an authenticated synthetic provider, and require separate live V2
  qualification against attested release binaries before publication.
- Offer guided Gentle Shell installation with Node/npm and Windows Go prerequisites and clear
  noninteractive instructions. Discover launchers in known npm locations.
- Qualify Gentle Shell independently on all three hosted CLI platforms, recording
  its launcher/Pi runtime pair and requiring native configuration, parent/child
  gateway, search, memory fixture and live tool evidence.

### Fixed

- Update rustls to 0.23.46 to address RUSTSEC-2026-0346 through RUSTSEC-2026-0349.
- Coordinate credential verification cache reads and writes so concurrent Windows
  launches do not fail when replacing a receipt.
- Keep the macOS Desktop checker waiting through incomplete accessibility focus
  reads while independent window ownership checks remain valid. Preserve the
  original deadline and reject changed ownership without replaying input.

## [0.1.22] - 2026-10-12

### Added

- Add `nanh gentle-shell` and `nanh doctor gentle-shell` as Pi launcher
  integrations. Preserve the selected Gentle Shell environment, native search,
  Engram and other providers while routing NaN parent and subagent requests
  through the authenticated gateway. Direct mode retains configured native NaN
  credentials or falls back to nanh credentials when none exist.

### Fixed

- Replace the unmaintained YAML parser dependency with YAML.org's maintained
  `yaml_serde` implementation, preserving native configuration values and tags.
- Keep bounded conformance output draining after truncation, avoiding artificial
  broken-pipe failures in verbose Pi sessions.
- Read Pi's runtime version from Gentle Shell's multi-line version output.
  Keep saved native provider URLs and headers from bypassing managed routing.
- Resolve the latest macOS Codex Desktop release when older Sparkle entries share
  a version, while still rejecting an ambiguous latest release. Preserve closed
  resolution diagnostics in the Desktop daily report.

## [0.1.21] - 2026-10-10

### Fixed

- Refresh the inspected Codex Desktop Windows baseline after the official MSIX
  download replaced the previously qualified package.
- Include the Hermes daily and native Prime Agent fixes from the unpublished
  v0.1.19 and v0.1.20 release attempts.

## [0.1.20] - 2026-10-10

### Fixed

- Support Prime Agent 0.10's Rust rewrite through native model configuration,
  reasoning controls and MCP search, while retaining extensions for older versions.
- Install frozen Prime Agent versions using the correct generation of its installer.

## [0.1.19] - 2026-10-10

### Fixed

- Restore Hermes daily version resolution and installation after upstream removed
  `ForceCommit` and switched to a placeholder packaging version.
- Honor custom Hermes homes and preserve installed dependencies during isolated
  launches without republishing shared launchers with temporary interpreter paths.

## [0.1.18] - 2026-10-07

### Fixed

- Fix startup compatibility refresh warnings when the downloaded history contains
  older DeepSeek Harness versions. The runtime now checks embedded minimums and
  fallback versions only for the running NaN release, while retaining evidence
  integrity checks for every release.

## [0.1.17] - 2026-10-07

### Fixed

- Preserve historical CLI compatibility evidence when a newer release raises a
  harness minimum; enforce current minimums only for the current release.
- Include the reasoning and native configuration fixes from the unpublished
  v0.1.16 draft, whose publication exposed this historical-feed validation bug.

## [0.1.16] - 2026-10-07

### Fixed

- Preserve model-aware reasoning levels, explicit off and automatic behavior across
  bridges and native clients, including maximum effort and Gemma startup defaults.
- Require Qwen Code 0.25.0 and DeepSeek Harness 0.2.0-rc.2 for the updated native
  configuration contracts.
- Keep saved OpenCode, Qwen, Aider, Pi, Prime Agent, OMP and Hermes configuration
  aligned with managed launches; restore reasoning choices that clients discarded.
- Configure modern DeepSeek Harness before first use and preserve native profile
  providers and credentials through configuration refresh and removal.

## [0.1.15] - 2026-10-06

### Changed

- Include explicitly activated hosted Desktop qualification hooks in release binaries and require twelve exact-binary Desktop cells before publication.

### Added

- Daily Desktop upstream detection, weekly twelve-cell source qualification and
  an exact-binary Desktop prerequisite for releases. New upstream bytes remain
  pending adapter review; hosted test hooks require explicit runtime activation.
- Independent `nanh-desktop-check` tooling for opt-in Desktop checks, private
  recovery state, sanitized reports and separately confirmed issue submission.
  Twelve inspected app/platform cells have completed native qualification.
- `nanh zed --provider-base-url` selects an explicit provider endpoint, matching
  the other Desktop integrations and enabling bounded local probe routing.
- Architecture-scoped Desktop evidence in compatibility feed v4, retaining
  independent deterministic and NaN checks while preserving v2/v3 consumers.
- Manual Desktop checks and digest-bound report approval tooling. Preserve the
  current hosted CLI gates and quarantine the earlier publication queue while
  source qualification remains distinct from published-binary evidence.
- Offline visual fallback for Desktop checks, using a bundled digest-pinned OCR
  helper and owned-window guards. Report schema v2 distinguishes accessibility
  and visual evidence while retaining legacy report validation.
- Credential-free Desktop preparation with exact executable identities and
  separate deterministic/live execution. Hosted installation includes official
  Windows packages, Claude Linux DEBs and Hermes source builds.

### Fixed

- Preserve explicitly typed provider overload failures in local HTTP and
  Responses streaming errors, allowing Codex to expose its native recovery UI.
  Other error classifications and retry policies remain unchanged.

## [0.1.14] - 2026-10-03

### Added

- Launch ZCode through NaN with `nanh zcode` (aliases `zai` and `zai-code`),
  private provider routing, live model discovery, native tools and managed search.
- Offer an independent ZCode installation from verified official sources on
  Linux, macOS and Windows, with dependency checks and a private configuration
  entrypoint binding.
- Configure ZCode for direct use with `nanh config zcode`, including reversible
  defaults, provider preservation, credential rotation and model catalog refresh.

## [0.1.13] - 2026-10-01

### Added

- Launch MiMo Code through NaN with `nanh mimo` (alias `mimo-code`), including
  dynamic model discovery, context limits, search, and selected-model routing
  for auxiliary requests. Provider configuration is scoped to the managed launch.
- Configure MiMo Code for direct use with `nanh config mimo`, including reversible
  defaults, copied credentials, catalog refresh, search, and JSONC preservation.

## [0.1.12] - 2026-09-26

### Added

- Select the default NaN image model with `--image-model`, which also enables
  images, or use `--image` for Flux. Hermes and OpenClaw can select Flux 2 Klein
  or Qwen Image 2.1 per tool call without changing the configured default.
  Qwen Image supports generation only; Flux remains available for editing.

### Changed

- Promote MiMo V2.6 Flash to the curated coding catalog with shared capabilities
  and descriptions; retain MiMo V2.5 only through live model discovery.
- Exclude Qwen Image 2.1 from text model catalogs.

- Replace the daily source detector with release-scoped CLI compatibility checks
  at 05:00 Europe/Madrid. Verify new upstream versions across their supported
  platforms and publish successful harness results to both compatibility feeds.

### Fixed

- Preserve Chat Completions token usage when a client disconnects after the
  terminal streaming event but before the HTTP response closes.

## [0.1.11] - 2026-09-22

### Fixed

- Inspect YAML search settings structurally so unrelated text cannot cause reserved
  MCP name conflicts or establish managed ownership; report malformed YAML safely.

- Move diagnostic capture disk writes off async routing workers, with bounded
  concurrent storage batches and no blocking threads reserved for idle writers.
- Recover native configuration, model catalogs and both receipts together when
  configure, refresh or removal fails. Preserve intervening user edits and retain
  private recovery snapshots when restoration cannot complete.

- Load the NaN provider on OMP 18.2 after its search API change, retaining
  authenticated native search and fallback support for older OMP versions.
- Send an application User-Agent, a default Kokoro voice, and the NaN Whisper
  model identifier from the media helper so live speech checks can complete.
- Distinguish media plan, speech synthesis, transcription, and image failures
  in canary reports, and clarify the live read probe's required response.

## [0.1.10] - 2026-09-21

### Added

- Require Linux, macOS and available Windows CLI live evidence before release
  publication, and automatically start verification-only checks for new drafts.
- Consolidate opt-in native Windows CLI diagnostics and modular hosted checks.
  Prime Agent and FX are explicitly skipped on Windows until official native
  distributions are available; skipped coverage never counts as passing.
- Include the Windows canary executable and its checksum in release assets.

### Fixed

- Select Cline's local session backend for JSON runs without overriding its
  data directory or enabling sandbox configuration.
- Generate capability-tagged media models for OpenClaw so transcription-enabled
  launches pass current configuration validation.
- Close owned Windows descendants before draining conformance output, and
  retain operational inventory failures instead of treating them as advisory drift.
- Preserve native exit codes when Windows PowerShell receives stderr warnings
  during live compatibility checks.

## [0.1.9] - 2026-09-18

### Fixed

- Allow self-updates to download release artifacts independently of the short
  metadata request timeout.

## [0.1.8] - 2026-09-18

### Fixed

- Escape paths in generated JSON configuration so OpenClaw can start with the
  search plugin on Windows, including temporary paths containing `Temp\2`.

- Check npm before offering npm-based harness installation and show platform-specific
  Node.js setup steps without requesting an error report when npm is missing.

- Explain that fx and Prime Agent do not yet support Windows before searching
  for executables or offering installation. Allow explicit `--executable` paths
  to try future compatible builds with nan-harness.

## [0.1.7] - 2026-09-16

### Added

- Add English and Spanish terminal messages, selected explicitly with
  `nanh language en` or `nanh language es` and stored in `preferences.json`.
  Machine output and child harness sessions remain language independent.

- Recover model discovery from a private, credential-bound cache when the NaN
  model endpoint is unavailable or returns an unusable catalog.

### Changed

- `nanh doctor` JSON uses schema version 9 and includes exact-version Desktop
  checks without treating deterministic evidence as a live NaN verification.

### Fixed

- Omit empty tool lists in the Chat Completions gateway so Pi can continue
  conversations with tool history after all tools are disabled.
- Keep the shared Windows search host isolated from the launcher's console when
  its Job Object prohibits process breakaway.

## [0.1.6] - 2026-09-11

### Fixed

- Save the compatibility cache with the required Windows file permissions.
- Check Pi's minimum Node.js version before installation and launch, with
  platform-specific instructions for updating Node.js.
- Find Windows `.cmd` installer shims such as `npm.cmd` when the package
  manager has no matching executable.
- Fix Windows installation in PowerShell 5.1 when the .NET architecture
  property is unavailable, including architecture detection under WOW64.
- Explain model guardrail rejections with a dedicated provider error code
  and a model-switch suggestion instead of a generic bridge failure.
- End turns with a local notice when the session token budget is reached,
  preserving the conversation and blocking further inference without error
  telemetry. Structured output, mandatory tool calls and permission decisions
  receive an explicit HTTP 400 before streaming.

### Changed

- Display DeepSeek V4.1 Flash in model catalogs while preserving the
  `deepseek-v4-flash` provider identifier and existing model settings.

### Added

- Enable `nanh search setup --local` on Windows x64 using a private Python
  environment, shared process supervision, and recoverable updates. Local
  installations generate private settings with loopback binding and JSON search.

- Add an optional SearXNG web-search backend. `nanh search setup --local`,
  `--docker`, or `--url https://...` opts in to a private, Docker-managed, or
  externally managed endpoint; `status`, `disable`, `update`, and `remove`
  manage that choice. Launches preserve existing search providers and support
  `--no-search` and `--force-search`; the persisted endpoint contains no
  SearXNG credential. See the
  [manual test runbook](docs/viability/searxng-manual-test.md).

## [0.1.5] - 2026-09-10

### Fixed

- Preserve observed provider usage when a bridge rejects response content, so
  malformed tool calls can recover without incorrectly blocking a session with
  `NH-BRIDGE-110`. Missing usage still blocks budgeted sessions.

## [0.1.4] - 2026-09-10

### Added

- Launch-wide `--session-max-tokens` admission budgets and native `--context`
  compaction targets for supported CLI and Desktop integrations. Budgets count
  observed provider input and output, preserve state across coordinator
  restarts, and document possible in-flight overshoot.

## [0.1.3] - 2026-09-09

### Fixed

- Managed Zed launches preserve their temporary provider credential when run
  without a terminal, preventing native login-shell loading from replacing it.
- Provider 429s without retry hints now wait 15–20, 30–40, then 45–60 seconds,
  including when the coordinator is unavailable. Retry pauses allow up to
  120 seconds combined while non-429 pauses remain limited to 45 seconds;
  send limits, provider hints and shared cooldowns are preserved.
- Windows Desktop sessions can create private state and reuse session locks
  without access-denied errors. CI reports each Desktop suite independently
  and runs the complete Claude and Hermes Desktop contracts on Windows.

## [0.1.2] - 2026-09-08

### Added

- `nanh doctor --offline` checks local harness state without NaN network
  requests or provider credential lookup, and explicitly reports skipped checks.
- Website pages include readable English content before JavaScript runs,
  including documentation links and installation commands.

### Fixed

- ChatGPT Desktop, Pen Desktop, Zed, and Hermes Desktop warn and continue when
  newer than the last tested version, without requiring `--allow-untested` or
  requesting an error report. Warnings distinguish detected and tested versions.

- Local harness version and capability probes have a 30-second deadline and
  a 1 MiB combined output limit, so hung or verbose probes cannot wait forever.
- Private diagnostic capture rejects saturated or oversized records before
  expensive encoding. Records above 8 MiB or beyond conservative expansion
  budgets are skipped and mark the capture incomplete, without affecting response
  delivery.
- Transparent Chat Completions streams no longer count an observed incomplete
  stream as a successful provider attempt; response bytes remain unchanged.
- Automatic retry pauses share a 45-second budget per logical request,
  including stream recovery. Provider retry hints are never shortened to fit,
  and extreme hints cannot overflow shared cooldown deadlines.
- Private diagnostic settings are replaced atomically. Invalid settings are
  reported instead of silently treated as disabled; `diagnostics off` preserves
  a private backup before recovering them.

### Changed

- `nanh doctor` JSON uses schema version 8, retains the offline mode flag, and
  distinguishes active, missing, changed, invalid and unreadable managed
  configurations. Invalid or unreadable configurations are reported as errors.

## [0.1.1] - 2026-09-07

### Added

- Agent-readable website metadata, static Markdown alternatives, a public crawl
  policy, and a generated sitemap.
- Optional WebMCP tools for searching documentation and opening sections in
  compatible browsers, with discovery metadata using the website's custom domain.
- Remote compatibility evidence for all registered CLI and Desktop harnesses,
  with a separate unified feed that preserves the legacy feed for older clients.
- `nanh chatgpt-desktop --startup-timeout <SECONDS>` to set an explicit startup
  deadline. Interactive launches otherwise wait for the app to connect, exit or
  be cancelled; noninteractive launches retain the 15-second deadline.

### Fixed

- Translating bridges reject oversized SSE events before parsing, preserve
  valid CR-delimited events, and only record validated stream completion.
- Final provider errors are read within a 64 KiB, two-second budget. Incomplete
  bodies use a safe fallback while preserving the upstream status, and private
  diagnostic capture omits partial error payloads.
- Provider errors with large or unfinished bodies no longer delay retries
  indefinitely. Private diagnostic capture retains only complete intermediate
  error bodies up to 64 KiB within a two-second deadline.
- Concurrent managed Codex launches preserve each other's temporary profiles,
  and failed profile creation preserves pre-existing files.
- ChatGPT Desktop can finish its initial setup without being closed after 15
  seconds during an interactive launch.
- Managed ChatGPT Desktop sessions preserve native configuration and unrelated
  preference changes, with recoverable restoration after an interrupted session.

### Changed

- `nanh doctor` JSON uses schema version 6. Desktop reports include the effective
  evidence source and application/runtime version bounds.
- Embedded compatibility evidence was refreshed for all 15 canary-verified
  harnesses.

## [0.1.0] - 2026-09-06

### Fixed

- Aider model settings now declare reasoning-effort support using Aider's
  compatible `accepts_settings` field.

### Added

- `nanh update` now installs the newest published and validated release, while
  automatic startup checks and new installations keep offering the release the
  maintainer recommends. Explicit updates never touch the startup cache or the
  skipped-version preference, and no path downgrades an installation.

### Changed

- The compatibility gate publishes a validated draft as a public release that
  is not marked as latest, and records it in the available-release feed.
  Recommending a published release is now an explicit maintainer step that
  reuses the same tag, binaries, and checksums, and runs only with the gate's
  complete receipt, a revalidated tag, checksum manifest and attestation, and
  downloaded proof that the release still carries the very update manifest and
  installable binaries the gate validated.
- Publication writers on the canary host now take an OS-backed exclusive lock
  that the kernel releases when a writer dies, replacing the owner-document
  lock whose stale recovery could retire a replacement live owner. This covers
  the release channels and the compatibility feed, and requires `perl`.
- The available-release feed keeps an immutable manifest per published release
  and derives the manifest clients read from it, so an interrupted or failed
  replacement is repaired by the next publication instead of leaving the feed
  without a manifest.

### Fixed

- Rejected API keys now explain how to update `NAN_API_KEY` or replace the
  saved key with `nanh auth login`.
- Explicit update fallback no longer reads or writes startup state, so a
  damaged startup cache cannot block checking the recommended release manually.

- Desktop error reports now use the canonical ChatGPT Desktop identifier and
  include Pen Desktop and Zed Desktop in the published telemetry schema.

- Coordinator control acknowledgements now use a 500ms per-operation deadline
  and close the lease on timeout or IPC failure, preventing a silent daemon
  from stalling bridge streams.

## [0.0.21] - 2026-09-05

### Changed

- Managed request coordination now uses a global protocol-v2 capacity window
  with foreground/background priority and separates model discovery from
  inference capacity learning.
- Managed Responses requests wait up to 60 minutes for coordinated capacity
  without falling through to an uncoordinated request. Initial-response and
  stream-inactivity budgets remain independent, and Responses clients receive
  protocol progress while queueing or waiting on upstream work.
- Provider capacity starts at two concurrent requests, grows gradually to a
  maximum of ten, and preserves temporary growth penalties across restarts.
- Responses recovery shares a maximum of eight provider sends across transport
  retries and generation recovery, while preserving separate capacity-wait,
  initial-response, and stream-inactivity budgets.

### Fixed

- Responses streams that stall or truncate before output is delivered are
  retried up to four times with coordinated backoff and a temporary capacity
  reduction. Empty output and incomplete custom-tool calls can use up to eight
  attempts, subject to the shared provider-send limit, without exposing
  incomplete reasoning. Exhaustion preserves the typed failure or delegates
  an incomplete `apply_patch` input to the harness's patch validator.
- Long Responses reasoning phases emit protocol-level progress events so Codex
  does not mistake active upstream work for an idle SSE connection.
- Responses, Anthropic, and fx streams now report `[DONE]` as a successful
  coordinator attempt instead of appearing as abandoned requests.
- Timeout and empty-response diagnostics retain sanitized phase, retry, and
  priority context for GlitchTip without including request contents.
- Empty completions keep subsequent retries cache-bypassed and add a unique
  internal system recovery instruction, including when provider response IDs
  differ or are unavailable.
- Initial-response timeouts and transport disconnects retry within the managed
  request before they are surfaced to the harness.
- After a capacity penalty, one full round of healthy saturated responses can
  restore a coordinator slot before the conservative hold timer expires.
- Concurrent harness startups wait for the private coordinator scope salt to
  finish publishing instead of treating its brief empty state as corruption.
- Incomplete custom-tool payloads, including truncated `apply_patch` calls, are
  recovered inside the bridge instead of causing repeated no-op Codex turns.

## [0.0.20] - 2026-09-04

### Added

- Managed bridge traffic is now coordinated per user, so concurrent harnesses
  share upstream provider requests instead of competing for them. The
  coordinator adapts to observed provider behavior and bounds its retries, and
  it fails open to direct local requests whenever it is unavailable, so a
  coordinator problem never blocks a launch.
- A private, opt-in diagnostic capture can now record bridge traffic locally
  when troubleshooting, with explicit enable, disable, status, and purge
  steps. It stays disabled by default, redacts structured credential and
  authentication fields, and never uploads anything. Captures remain on the
  machine until they are purged, and the recorded prompts, model output, tool
  data, and attachments stay sensitive: review them before sharing.

## [0.0.19] - 2026-09-03

### Added

- Added an experimental, launch-only Zed desktop integration backed by the
  authenticated Chat Completions gateway and reversible JSONC settings. Zed
  1.18.0 is live-verified on macOS; Linux and Windows remain contract-only, and
  the integration remains outside the stable release surface.

### Fixed

- Upstream requests now allow 90 seconds for the initial response and two
  minutes between response chunks, reducing premature disconnections during
  extended model reasoning.
- Model preferences now preserve selections for newer harnesses and
  experimental desktop integrations when another selection is saved during a
  staged upgrade.

## [0.0.18] - 2026-09-03

### Added

- GLM 5.3 now has a bundled 1M-context multimodal profile with low, medium,
  and high reasoning-effort controls.

### Changed

- The shorter public command alias is now `nanh`; `nan-harness` remains the
  canonical executable and product name, and the previous `nan` alias is no
  longer installed. Existing managed `nan` receipts remain uninstallable, and
  rerunning the installer migrates only aliases that point to nan-harness while
  preserving unrelated `nan` commands.
- Claude Code 2.1.243 and newer now show explicit standard and 1M-context
  variants for eligible discovered models, with standard context remaining the
  default.
- DeepSeek V4 Flash now exposes and forwards its newly available vision input
  across supported harnesses.

### Fixed

- Release canary live probes now invoke the installed `nanh` alias.

## [0.0.17] - 2026-09-02

### Added

- Interactive managed harness sessions now show rotating startup and successful-session messages.

### Changed

- Managed harness launch announcements now focus on harness and model selection,
  while newer-version compatibility warnings lead with the detected and confirmed
  versions before a rotating nerd-culture sign-off.
- Explicit native headless modes now suppress interactive wrapper prompts and
  session messages even when launched from a terminal.
- Managed harness and Desktop sessions now show a compact community-style token
  usage summary with per-model totals when more than one model is used.

### Fixed

- Canary compatibility validation now treats tool-inventory drift as advisory
  when the harness still passes its required runtime scenarios, avoiding
  unnecessary forward-compatibility warnings after non-breaking tool changes.

## [0.0.16] - 2026-09-01

### Added

- Added experimental Pen Desktop support on macOS, Windows, and Linux. `nan pen`
  injects the account's current text-model catalogue through an authenticated
  launch-scoped Chat Completions gateway, restores Pen's prior configuration on
  exit, reports token usage, and supports receipt-backed recovery. `nan config
  pen` provides an optional persistent native provider lifecycle.

### Fixed

- Codex conformance now accepts `update_plan` as version-dependent, matching
  Codex 0.152.0 while preserving coverage for versions that expose the tool.
- Text-model discovery and gateway `/v1/models` responses now exclude
  `minimax-h3`, a text-to-video model, using the same central non-coding filter
  as Whisper, embeddings, reranking, speech, and image generation models.

## [0.0.15] - 2026-08-31

### Added

- Added Oh My Pi (OMP) 18.0.11 as the fifteenth supported harness, including
  managed and native NaN routing, interactive installation, pinned
  conformance, canary coverage, and an authenticated-provider-aware
  `web_search` fallback to NaN.
- `nan chatgpt-desktop` now supports the official ChatGPT Desktop app for
  Linux (preview, `.deb` and `.rpm` packages) using the same Responses bridge,
  managed profile, and recovery contracts as macOS and Windows, with
  contract-only compatibility evidence pending a live Linux verification.

### Fixed

- Direct Chat Completions harnesses now attribute provider-reported token usage
  to the model requested on each turn, so in-session model changes are shown
  separately in the final usage summary.

## [0.0.14] - 2026-08-31

### Added

- Added visible experimental previews for ChatGPT Desktop (`codex-desktop` as an
  alias), Claude Desktop, and Hermes Desktop, with inert dry runs, isolated
  receipt-backed recovery, independent model memory, local compatibility
  evidence, Desktop-safe telemetry identity, and provider usage summaries.
- `nan doctor` now reports experimental Desktop harnesses separately from the
  14 stable harnesses, and `nan config hermes-desktop` is an exact alias for the
  existing shared Hermes native configuration lifecycle.

### Fixed

- OpenClaw 2026.8.1 conformance now tracks its current built-in tool inventory
  and environment-bound tool behavior.
- Installer lifecycle checks now keep every Desktop home and configuration path
  inside their temporary test environment and ignore unrelated running apps.
- Pi and Prime Agent now defer automatic NaN `web_search` registration until
  package extensions have loaded, preventing conflicts with `pi-web-access` or
  any other package that exposes the same tool; forced search retains NaN
  precedence, and native configurations migrate from the managed search MCP.

## [0.0.13] - 2026-08-30

### Added

- Supported harnesses now receive an authenticated NaN web-search fallback when
  no recognized search provider is configured, with `--no-search` and
  `--force-search` overrides for managed launches.
- `nan completions <shell>` now generates completion scripts for Bash, Zsh,
  Fish, and PowerShell directly from the CLI definition.

### Changed

- Native `nan config` setup now applies and records the same web-search policy,
  preserving user-owned providers and reusing an existing managed NaN search.
- CLI help now provides quickstart examples, wraps to the terminal, suggests
  nearby commands for typos, and replaces the terse bare-`nan` error with the
  full help while preserving its exit status.
- Harnesses now remember successful model selections independently, validate
  explicit choices against one live catalog with clear warnings, safely recover
  vanished implicit choices, and show actionable model-selection guidance.
- Harness launches now reuse one credential-scoped model catalog snapshot across
  credential verification, runtime preparation, and same-launch fallback attempts.
- Streaming bridges now share fail-closed typed SSE parsing, while fx avoids
  retaining unused response text or cloning JSON deltas.
- Fx reasoning-effort forwarding now follows catalog policy instead of model
  family names.
- Release verification now reuses the exact successful `main` CI result,
  shards pinned harness conformance, and can run the Linux and macOS
  compatibility lanes concurrently from suite-local bootstrapped Tart images
  while preserving the complete 28-cell gate.

### Fixed

- Pinned release conformance now recognizes DeepSeek Harness's managed
  `web_search` tool, permits only Cline's required npm install scripts, and
  refreshes its binary cache after platform dependencies are available.
- Release conformance now accepts the explicitly named managed-search MCP tool
  when OpenCode or Kimi Code connects it before the first model request, and
  records safe inventory diagnostics in private canary logs.
- Search transports now keep model discovery independent from search policy and
  enforce query, MCP-message, and chunked-response limits before buffering
  oversized payloads.
- Saved credentials and verification receipts now repair loosened private-file
  protection before reading, and fail closed when that repair cannot be applied.
- Private runtime configuration directories are now created with owner-only
  protection before any launch data can be written into them.
- Model discovery now rejects successful catalog responses larger than 1 MiB
  and bounds provider error bodies before producing safe diagnostics.

## [0.0.12] - 2026-08-29

### Added

- Harness sessions now finish with a local `stderr` summary of provider-reported
  input and output tokens, grouped by the model that served each request and
  marked when the available totals are partial.
- OpenAI Chat Completions harness commands now provide `--no-chat-gateway` as a
  diagnostic escape hatch for launching without the local gateway.
- `nan doctor --json` now reports the discovered coding-model capabilities and
  the text report includes a compact model catalog.
- Harness launches now announce the selected model and reasoning state, while
  non-zero exits suggest running `nan doctor` for setup diagnostics.
- Interactive API-key onboarding now links to https://nan.builders/ and suggests
  starting the first harness with `nan pi` after a successful save.

### Changed

- Pinned conformance now covers Claude Code 2.1.251 (including `ListAgents`)
  and fx 0.0.7's revised native tool inventory.
- Harnesses that speak OpenAI Chat Completions now connect through an
  authenticated loopback gateway by default, keeping the provider credential in
  nan-harness and enabling gateway-level usage accounting.
- `nan doctor` now discovers all harnesses concurrently with bounded worker
  execution while preserving stable output ordering.
- Compatibility canaries now separate scheduled health checks from an explicit,
  resumable release gate with bounded execution, signed-asset revalidation,
  private failure notifications, host preflight checks, and local retention.

### Fixed

- Session shutdown now waits for every in-flight provider response to confirm
  usage or be recorded as incomplete before printing the final summary.
- Pi installation on macOS now prefers Homebrew's Node.js in the installer
  subprocess when another Node version manager shadows Homebrew on `PATH`.
- Harness launches and doctor checks now detect an inaccessible terminal working
  directory before discovery or credential setup, show clear recovery guidance,
  and attach only fixed allowlisted guidance to diagnostic reports.

## [0.0.11] - 2026-08-27

### Added

- Qwen 3.8 Flash and GLM 5.3 Flash now receive bundled 1M-context, vision,
  and model-specific reasoning profiles whenever they appear in the
  credential-scoped NaN catalog, while newly discovered unknown models remain
  dynamically usable.

### Changed

- The website now uses shorter workflow copy, an updated page title, and social
  preview metadata for richer link previews.
- Release binaries now use Thin LTO, a single codegen unit, and stripped symbols,
  reducing the measured `nan-harness` binary size by about 36%.
- Startup now refreshes update and compatibility information concurrently,
  reducing launch latency while preserving the existing warning and fallback
  behavior.
- Streaming bridges now parse each upstream SSE frame once, reducing repeated
  JSON work without changing translated events.

### Fixed

- Windows private credential files, managed configurations, temporary launch
  configurations, and telemetry files now use a protected DACL for the current
  process user and `SYSTEM` instead of relying on inherited ACLs; file-backed
  persistence fails closed when hardening cannot be applied.
- Repeated Ctrl+C now force-stops an unresponsive harness without waiting for the
  graceful shutdown period, while interrupts racing a child exit remain normal
  cancellation outcomes.
- Remote provider and GlitchTip endpoints now require HTTPS, while loopback
  HTTP remains available for local development and testing.
- The fx gateway now rejects truncated upstream SSE streams and incomplete tool
  calls instead of emitting a successful finish event.
- Dry-run launch plans now derive bundled-model metadata from the shared catalog,
  so GLM 5.2 is reported consistently as bundled and qualified.

## [0.0.10] - 2026-08-25

### Fixed

- Upstream bridges now bound both the wait for an initial response and inactivity
  between streamed chunks, while allowing healthy long-running streams to continue.
- Responses web-search references are now isolated by session and bounded in
  memory, preventing concurrent sessions from resolving the same ref ID to
  different URLs.
- Anthropic and Responses bridges now reject upstream SSE streams that end before
  the required `[DONE]` marker instead of completing partial text or tool calls.
- Non-fatal automatic update failures are now delivered to GlitchTip when anonymous
  telemetry is enabled, while the requested harness still starts normally.

## [0.0.9] - 2026-08-24

### Fixed

- Unix self-updates now replace the canonical `nan-harness` executable when the
  process was started through the installed relative `nan` command alias.

## [0.0.8] - 2026-08-24

### Added

- GLM 5.2 exposes low, medium, and high reasoning effort where harnesses support
  native reasoning controls.
- Local bridge failures can be reported through the existing GlitchTip telemetry
  flow without including provider responses, prompts, or credentials.
- Error reports use a typed schema v3 with actionable reasons, safe
  family-specific details, normalized model context for model-specific failures,
  and anonymous installation correlation.

### Changed

- Chat bridge requests retry bounded transient transport failures and HTTP 502,
  503, and 504 responses before returning an error to the harness.
- GlitchTip delivery allows ten seconds per attempt and retries one transient
  transport or server failure before retaining the report for later delivery.
- Draft GitHub releases use the matching version section from `CHANGELOG.md` as
  their release notes.
- Telemetry-off installations retain their random diagnostic identifier without
  enabling analytics or automatic delivery, so separately consented reports can
  be correlated safely.

### Fixed

- Clean canaries retry bounded SSH transport failures independently from
  harness-step attempts, including transient macOS authentication drops.
- Release canaries verify Hermes, OpenClaw, and fx native tool-success evidence
  through durable side effects or structured metadata even when those harnesses
  omit the read result from their final visible response.
- Expected `--dry-run` validation failures and development builds without an
  update channel no longer create actionable telemetry reports.
- Claude Code prioritizes GLM 5.2 over Gemma 4 in its curated four-slot picker and
  switches to complete gateway discovery when a credential exposes a model outside
  that verified set, while preserving Qwen 3.6 native Auto mode.
- Codex Plan mode no longer fails when it applies `medium` reasoning to models
  with toggle-only, always-on, or unprofiled reasoning capabilities.
- Disabled telemetry asks for consent at most once for a batch of related launch
  errors, while non-fatal compatibility refresh warnings are reported only when
  telemetry is enabled.
- Local bridge failures no longer attach synthetic HTTP response statuses that
  violate the telemetry contract and silently discard consented reports.
- Telemetry now explains when an internal contract violation prevents a report
  from being prepared safely instead of returning without delivery status.
- Bridge diagnostics use an event queue and are drained during shutdown instead
  of overwriting earlier failures.
- OpenClaw deterministic tool checks accept its punctuation-free call and result
  identifiers while retaining strict tool, argument, result, and filesystem
  assertions.
- The latest-harness detector activates managed Kimi and Hermes installation
  paths in its own process and preserves bounded `doctor` diagnostics in CI logs.
- Release note extraction recognizes dated Keep a Changelog headings and fails
  instead of silently publishing an empty section.

## [0.0.7] - 2026-08-23

### Added

- `nan config` can install, inspect, refresh, and safely remove native NaN
  provider configuration for 11 harnesses, including copied saved credentials,
  dynamic model catalogs, and reversible default selections.
- Credential health distinguishes the effective environment key, the key saved
  by nan-harness, and native configurations that still contain an older key.
- `nan doctor --json` provides stable, safe-to-share machine-readable
  diagnostics for support and automated compatibility checks.
- Clean Linux and macOS compatibility canaries cover installation and real tool
  use for every supported harness before a draft release can be promoted.
- Release-scoped schema-v2 compatibility publication records deterministic and
  live evidence per harness with monotonic versions and timestamps.
- The canary UX catalog covers native configuration consent, stale copied keys,
  user-edited files, and credential-aware logout behavior.

### Changed

- Compatibility canary publication now verifies exact-tag release attestations
  and checksums before execution, stages only verified release assets, fails
  closed on unvalidated reports and ambiguous feed reads, and preserves
  recoverable remote candidates and last-known-good feed backups during
  replacement; release-gate cooldowns begin only after asset verification.
- Runtime compatibility refresh rejects empty schema-v2 release lists, and
  compatibility evidence preserves the newer timestamp when a newer version
  advances the same record.
- Compatibility evidence now requires an overall passed report, preserves
  historical release records exactly, and keeps compatibility-release creation
  and updates out of hosted release CI.
- Source/main detector failures and report serialization failures now fail the
  detector workflow while still attempting a safe report for every harness.
- Harness launch commands no longer expose `--persist` or `--unpersist`;
  long-lived native setup is an explicit configuration workflow that never
  launches the harness or copies `NAN_API_KEY` from the environment.
- Successful launch-time API-key verification is cached for one hour, while
  authentication and native-configuration commands always validate against the
  current NaN model catalog.
- `nan auth logout` and `nan uninstall` can remove every configuration managed
  by nan-harness before deleting its saved API key.
- `nan-harness` is the canonical executable and release artifact name; `nan`
  remains the shorter command alias.
- User-facing copy now distinguishes the nan-harness application from the NaN
  provider.
- Scheduled regressions require two consecutive matching failures before a
  public issue is created, and recoveries close the existing issue.
- Manual canary runs are dry runs by default; only scheduled daily, weekly, and
  release-gate wrappers publish validated compatibility-feed updates.

### Fixed

- Release canary specifications preserve jq variables when validating each
  deterministic conformance report.
- Failed deterministic canaries retain their bounded conformance JSON in the
  private host log so the failing scenario can be diagnosed safely.
- Codex conformance accepts the version-dependent native tools introduced in
  Codex CLI 0.149.0 without weakening the required core inventory.
- Hermes conformance accepts only the declared environment-dependent browser
  tool variants instead of rejecting every non-empty declared variant.
- OpenClaw conformance preserves strict tool-call validation while accepting
  the punctuation-free result identifiers emitted by the current harness.
- DeepSeek Harness live canaries verify a real file-writing side effect instead
  of relying on a read marker that its headless output does not expose.
- Prime Agent canary installations bound and retry every nested download made
  by the upstream installer instead of waiting indefinitely on an unavailable
  endpoint.
- Disposable Tart guests ignore host SSH-agent identities and authenticate only
  with the canary password, preventing macOS connection failures on busy agents.
- Qwen Code 0.22.0 keeps `list_directory` available in managed launches and
  native setup while preserving a user's previous tool setting on removal.
- Release installers preserve unrelated `nan` commands and only migrate known
  legacy nan-harness installations.
- Actionable local runtime requirements are presented as setup guidance instead
  of nan-harness errors, do not trigger reports, and include commands to fix and
  retry.
- Automatic update checks refresh cached "no update" results after one hour
  instead of delaying newly published releases for up to a day.

## [0.0.6] - 2026-08-21

### Added

- Native Codex configuration profiles apply NaN routing per launch while
  preserving the user's normal configuration, sessions, hooks, and policies.
- Codex model and reasoning selections made through `/model` are remembered for
  later nan-harness launches without modifying the user's base Codex
  configuration.

### Fixed

- DeepSeek Harness dry runs no longer require Node.js, and post-install runtime
  verification no longer writes state into the user's home directory.

## [0.0.5] - 2026-08-21

### Added

- Public landing page and documentation site with an accessible, continuously
  scrolling harness selector.

### Changed

- Kimi Code compatibility now covers its 0.38 configuration and tool behavior.
- Website installation guidance is shorter and harness branding uses canonical
  project assets.

### Fixed

- Installer downloads now report failures clearly and use bounded retries
  instead of potentially waiting indefinitely.
- Codex launches from the user's home directory isolate project-local Codex
  configuration without discarding existing user settings.

## [0.0.4] - 2026-08-20

### Fixed

- Usage telemetry distinguishes harness launches from local management
  operations without collecting prompts, outputs, or tool payloads.

## [0.0.3] - 2026-08-20

### Added

- Guided `NAN_API_KEY` onboarding securely stores credentials for later runs.
- `nan doctor` can produce a safe whole-system diagnostic report for support.
- Managed uninstall removes nan-harness and reverses persistent harness
  configuration created by the installation.

### Changed

- CLI harness names align with their executable commands, and the internal
  launch-plan validation command is no longer exposed to users.

### Fixed

- Harness version detection retries transient process failures before reporting
  an error.

## [0.0.2] - 2026-08-20

### Fixed

- Compatibility metadata refresh follows trusted redirects from GitHub release
  assets.
- Release version synchronization includes the repository maintenance tool.

## [0.0.1] - 2026-08-20

### Added

- Rust CLI with `nan-harness` as the project command and `nan` as its short alias.
- NaN routing for Claude Code, Codex, OpenCode, Hermes, Pi, Prime Agent,
  DeepSeek Harness, OpenClaw, Cline, Qwen Code, Kimi Code, Aider, Goose, and fx.
- Dynamic NaN model discovery, model selection, compatibility diagnostics, and
  reversible persistent configuration where supported by each harness.
- Anthropic Messages, OpenAI Responses, and fx AI Gateway protocol bridges.
- Supervised process lifecycle, private temporary overlays, secret redaction,
  resumable native harness behavior, and deterministic tool conformance tests.
- Opt-in usage and error telemetry with one-time error reporting when telemetry
  is disabled.
- Signed release attestations, checksum-verified installers, native self-update,
  startup update prompts, daily compatibility canaries, and a monotonic remote
  verification feed.

[Unreleased]: https://github.com/DavidLMS/nan-harness/compare/v0.1.40...HEAD
[0.1.40]: https://github.com/DavidLMS/nan-harness/compare/v0.1.39...v0.1.40
[0.1.39]: https://github.com/DavidLMS/nan-harness/compare/v0.1.38...v0.1.39
[0.1.38]: https://github.com/DavidLMS/nan-harness/compare/v0.1.37...v0.1.38
[0.1.37]: https://github.com/DavidLMS/nan-harness/compare/v0.1.36...v0.1.37
[0.1.36]: https://github.com/DavidLMS/nan-harness/compare/v0.1.35...v0.1.36
[0.1.35]: https://github.com/DavidLMS/nan-harness/compare/v0.1.34...v0.1.35
[0.1.34]: https://github.com/DavidLMS/nan-harness/compare/v0.1.33...v0.1.34
[0.1.33]: https://github.com/DavidLMS/nan-harness/compare/v0.1.32...v0.1.33
[0.1.32]: https://github.com/DavidLMS/nan-harness/compare/v0.1.31...v0.1.32
[0.1.31]: https://github.com/DavidLMS/nan-harness/compare/v0.1.30...v0.1.31
[0.1.30]: https://github.com/DavidLMS/nan-harness/compare/v0.1.29...v0.1.30
[0.1.29]: https://github.com/DavidLMS/nan-harness/compare/v0.1.28...v0.1.29
[0.1.28]: https://github.com/DavidLMS/nan-harness/compare/v0.1.27...v0.1.28
[0.1.27]: https://github.com/DavidLMS/nan-harness/compare/v0.1.26...v0.1.27
[0.1.26]: https://github.com/DavidLMS/nan-harness/compare/v0.1.25...v0.1.26
[0.1.25]: https://github.com/DavidLMS/nan-harness/compare/v0.1.24...v0.1.25
[0.1.24]: https://github.com/DavidLMS/nan-harness/compare/v0.1.23...v0.1.24
[0.1.23]: https://github.com/DavidLMS/nan-harness/compare/v0.1.22...v0.1.23
[0.1.22]: https://github.com/DavidLMS/nan-harness/compare/v0.1.21...v0.1.22
[0.1.21]: https://github.com/DavidLMS/nan-harness/compare/v0.1.20...v0.1.21
[0.1.20]: https://github.com/DavidLMS/nan-harness/compare/v0.1.19...v0.1.20
[0.1.19]: https://github.com/DavidLMS/nan-harness/compare/v0.1.18...v0.1.19
[0.1.18]: https://github.com/DavidLMS/nan-harness/compare/v0.1.17...v0.1.18
[0.1.17]: https://github.com/DavidLMS/nan-harness/compare/v0.1.16...v0.1.17
[0.1.16]: https://github.com/DavidLMS/nan-harness/compare/v0.1.15...v0.1.16
[0.1.15]: https://github.com/DavidLMS/nan-harness/compare/v0.1.14...v0.1.15
[0.1.14]: https://github.com/DavidLMS/nan-harness/compare/v0.1.13...v0.1.14
[0.1.13]: https://github.com/DavidLMS/nan-harness/compare/v0.1.12...v0.1.13
[0.1.12]: https://github.com/DavidLMS/nan-harness/compare/v0.1.11...v0.1.12
[0.1.11]: https://github.com/DavidLMS/nan-harness/compare/v0.1.10...v0.1.11
[0.1.10]: https://github.com/DavidLMS/nan-harness/compare/v0.1.9...v0.1.10
[0.1.9]: https://github.com/DavidLMS/nan-harness/compare/v0.1.8...v0.1.9
[0.1.8]: https://github.com/DavidLMS/nan-harness/compare/v0.1.7...v0.1.8
[0.1.7]: https://github.com/DavidLMS/nan-harness/compare/v0.1.6...v0.1.7
[0.1.6]: https://github.com/DavidLMS/nan-harness/compare/v0.1.5...v0.1.6
[0.1.5]: https://github.com/DavidLMS/nan-harness/compare/v0.1.4...v0.1.5
[0.1.4]: https://github.com/DavidLMS/nan-harness/compare/v0.1.3...v0.1.4
[0.1.3]: https://github.com/DavidLMS/nan-harness/compare/v0.1.2...v0.1.3
[0.1.2]: https://github.com/DavidLMS/nan-harness/compare/v0.1.1...v0.1.2
[0.1.1]: https://github.com/DavidLMS/nan-harness/compare/v0.1.0...v0.1.1
[0.1.0]: https://github.com/DavidLMS/nan-harness/compare/v0.0.21...v0.1.0
[0.0.21]: https://github.com/DavidLMS/nan-harness/compare/v0.0.20...v0.0.21
[0.0.20]: https://github.com/DavidLMS/nan-harness/compare/v0.0.19...v0.0.20
[0.0.19]: https://github.com/DavidLMS/nan-harness/compare/v0.0.18...v0.0.19
[0.0.18]: https://github.com/DavidLMS/nan-harness/compare/v0.0.17...v0.0.18
[0.0.17]: https://github.com/DavidLMS/nan-harness/compare/v0.0.16...v0.0.17
[0.0.16]: https://github.com/DavidLMS/nan-harness/compare/v0.0.15...v0.0.16
[0.0.15]: https://github.com/DavidLMS/nan-harness/compare/v0.0.14...v0.0.15
[0.0.14]: https://github.com/DavidLMS/nan-harness/compare/v0.0.13...v0.0.14
[0.0.13]: https://github.com/DavidLMS/nan-harness/compare/v0.0.12...v0.0.13
[0.0.12]: https://github.com/DavidLMS/nan-harness/compare/v0.0.11...v0.0.12
[0.0.11]: https://github.com/DavidLMS/nan-harness/compare/v0.0.10...v0.0.11
[0.0.10]: https://github.com/DavidLMS/nan-harness/compare/v0.0.9...v0.0.10
[0.0.9]: https://github.com/DavidLMS/nan-harness/compare/v0.0.8...v0.0.9
[0.0.8]: https://github.com/DavidLMS/nan-harness/compare/v0.0.7...v0.0.8
[0.0.7]: https://github.com/DavidLMS/nan-harness/compare/v0.0.6...v0.0.7
[0.0.6]: https://github.com/DavidLMS/nan-harness/compare/v0.0.5...v0.0.6
[0.0.5]: https://github.com/DavidLMS/nan-harness/compare/v0.0.4...v0.0.5
[0.0.4]: https://github.com/DavidLMS/nan-harness/compare/v0.0.3...v0.0.4
[0.0.3]: https://github.com/DavidLMS/nan-harness/compare/v0.0.2...v0.0.3
[0.0.2]: https://github.com/DavidLMS/nan-harness/compare/v0.0.1...v0.0.2
[0.0.1]: https://github.com/DavidLMS/nan-harness/releases/tag/v0.0.1
