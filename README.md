# nan-harness

<p align="center">
  <img src="assets/nan-harness-banner.png" alt="nan-harness" width="100%">
</p>

[![CI](https://github.com/DavidLMS/nan-harness/actions/workflows/ci.yml/badge.svg)](https://github.com/DavidLMS/nan-harness/actions/workflows/ci.yml)
[![Latest release](https://img.shields.io/github/v/release/DavidLMS/nan-harness?sort=semver)](https://github.com/DavidLMS/nan-harness/releases/latest)
[![Downloads](https://img.shields.io/github/downloads/DavidLMS/nan-harness/total)](https://github.com/DavidLMS/nan-harness/releases)
[![License](https://img.shields.io/github/license/DavidLMS/nan-harness)](LICENSE)
[![MSRV](https://img.shields.io/badge/MSRV-1.97.1%2B-dea584?logo=rust&logoColor=white)](rust-toolchain.toml)

Run any supported AI coding harness with [NaN](https://nan.builders/).

nan-harness is a Rust CLI and compatibility layer for AI coding harnesses. Run
`nanh <harness>` to check compatibility, discover available NaN models,
prepare the connection, and supervise the process without changing the
harness's persistent provider configuration. Advanced users can configure a
supported harness for direct use with NaN by running `nanh config <harness>`, then
start the harness directly.

It works with the harnesses you already use.

For Hermes and OpenClaw, `--image-model qwen-image-2.1` enables NaN image
generation with Qwen as the default. Use `--image` for Flux, or ask the agent
to use either model for an individual image. See [image generation](#image-generation).

## Supported harnesses

| Recommended command | Harness | Transport | Native setup |
| --- | --- | --- | --- |
| `nanh aider` | [Aider](https://aider.chat/) | OpenAI Chat Completions | Optional |
| `nanh cline` | [Cline](https://cline.bot/) | OpenAI Chat Completions | Optional |
| `nanh goose` | [Goose](https://github.com/block/goose) | OpenAI Chat Completions | Optional |
| `nanh claude` | [Claude Code](https://www.anthropic.com/claude-code) | Anthropic Messages bridge | Not available |
| `nanh codex` | [Codex](https://openai.com/codex/) | OpenAI Responses bridge | Not available |
| `nanh opencode` | [OpenCode](https://opencode.ai/) | OpenAI Chat Completions | Optional |
| `nanh qwen` | [Qwen Code](https://qwenlm.github.io/qwen-code-docs/en/users/overview) | OpenAI Chat Completions | Optional |
| `nanh pi` | [Pi](https://pi.dev/) | OpenAI Chat Completions | Optional |
| `nanh kimi` | [Kimi Code](https://www.kimi.com/code) | OpenAI Chat Completions | Optional |
| `nanh openclaw` | [OpenClaw](https://openclaw.ai/) | OpenAI Chat Completions | Optional |
| `nanh vibe` | [Mistral Vibe](https://mistral.ai/products/vibe) | OpenAI Chat Completions | Optional |
| `nanh hermes` | [Hermes Agent](https://hermes-agent.nousresearch.com/) | OpenAI Chat Completions | Optional |
| `nanh omp` | [Oh My Pi](https://omp.sh/) | OpenAI Chat Completions | Optional |
| `nanh mimo` | [MiMo Code](https://github.com/XiaomiMiMo/MiMo-Code) | OpenAI Chat Completions | Optional |
| `nanh zcode` | [ZCode](https://github.com/zai-org/ZCode) | OpenAI Chat Completions | Optional |
| `nanh prime-agent` | [Prime Agent](https://github.com/PrimeIntellect-ai/prime-agent) | OpenAI Chat Completions | Optional |
| `nanh dsh` | [DeepSeek Harness](https://deepseek.com/harness/en/) | OpenAI Chat Completions | Optional |
| `nanh fx` | [fx](https://fx.sh/) | fx AI Gateway bridge | Not available |

The Prime Agent and fx integrations do not yet support Windows. On Windows,
`nanh prime` and `nanh fx` explain this before searching for an executable or
trying to install one. When a Windows build becomes available, you can try it
with `nanh <harness> --executable <path>`; the usual version and launch checks
still apply. Linux and macOS launches are unchanged.

With Hermes 0.22 or newer, `nanh hermes` keeps conversations in a separate,
persistent NaN profile. Native resume and continue commands reopen that profile's
history. Your usual Hermes conversations, settings and automation remain in
their original home. Each launch refreshes the NaN connection and closes its
owned foreground gateway before removing the temporary connection settings.

`nanh mimo` (alias `nanh mimo-code`) launches MiMo Code with the selected NaN
model for the main agent, model tiers and auxiliary requests. It injects the
provider configuration for that process and keeps MiMo's existing session home.
Use `nanh config mimo` to copy the saved credential and model catalog for direct
launches with `mimo`. Native configuration supports `--status`, `--refresh`, and
`--remove`, and respects `MIMOCODE_HOME` and the XDG configuration/data paths.

`nanh zcode` (aliases `nanh zai` and `nanh zai-code`) uses ZCode's native
terminal interface and session history. If the command is missing, nanh offers
to build the verified official source revision with Git, Node.js 24.14 or later,
and pnpm 10.33.2. It installs an independent `zcode` command in `~/.local/bin`
(on Windows, `%USERPROFILE%\.local\bin\zcode.cmd`); no CLI is embedded in nanh.
The build adds a small entrypoint binding to ZCode's public configuration API
so managed search settings remain private to each launch. Ordinary `zcode`
invocations retain the upstream startup behavior. Add the installation directory
to `PATH` to use that command directly; nanh also discovers it without a PATH change.

Use `nanh config zcode` for native setup, with the usual `--status`, `--refresh`,
and `--remove` lifecycle. It preserves unrelated providers and settings and
respects `ZCODE_PERSONAL_PROVIDER_CONFIG_FILE` and `ZCODE_DATA_BASE_DIR`.
Managed launches require the local chat gateway because ZCode needs an inline
credential in its provider file; nanh writes a launch token there instead of
the real NaN key. An independently built, unadapted CLI can run through nanh
with `--no-search`. A native compaction override through `--context` is not
supported in this version.

`nanh vibe` (alias `nanh mistral-vibe`) launches Mistral Vibe 3.1.4 or newer with the
selected NaN model. If Mistral Vibe is missing, nan-harness offers to install it with
the official installer on macOS and Linux, or with
`uv tool install --python 3.14 mistral-vibe` on Windows, which requires
[uv](https://docs.astral.sh/uv/). Use `nanh config vibe` to add the NaN provider,
models and `active_model` to `$VIBE_HOME/config.toml` (default `~/.vibe`) and the
saved key to `$VIBE_HOME/.env` as `NAN_VIBE_API_KEY`, for direct launches with
`vibe`. It owns only those nan-harness entries, leaves your other providers,
models, MCP servers and `.env` lines alone, and supports `--status`, `--refresh`
and `--remove`.

Harnesses that use OpenAI Chat Completions use an authenticated local gateway by
default. This enables features such as reporting token usage when a session ends.

### Gentle Shell (Pi launcher)

`nanh gentle-shell` launches your existing Gentle Shell environment through NaN.
It requires gentle-pi 4.1 or newer, Pi 1.1 or newer, and Node 22.19 or newer.
On Windows the upstream installer also requires Go 1.25.10 or newer to build its
Gentle AI companion.
If the launcher is missing, an interactive terminal offers to install the official
`gentle-pi` npm package. Noninteractive and dry-run commands print installation
instructions without installing. You can also install it yourself with
`npm install --global gentle-pi`. Use `--executable <path>` for an explicit launcher.

```sh
nanh gentle-shell
nanh gentle-shell --model qwen4-35b-a3b
nanh gentle-shell --no-chat-gateway
nanh gentle-shell --force-search
nanh gentle-shell -- --link
nanh gentle-shell -- --home /path/to/agent
nanh doctor gentle-shell --offline
```

By default, nanh replaces only the launch-local `nan` provider connection with
its authenticated gateway. Gentle Shell's home selection, packages, sessions,
Engram and other providers remain under Gentle Shell's control. Owned
subagents inherit the same NaN connection, and their gateway requests contribute
to session usage. No installed package or persistent provider file is patched.

With `--no-chat-gateway`, an already configured native NaN provider is retained.
If it has no credential, nanh prepares its direct NaN provider using the normal
nanh credential workflow. A malformed or rejected native credential is an
error, not permission to silently switch accounts. Native API-key credentials
support literal values, Pi's `$NAME`/`${NAME}` templates and bounded `!command`
resolution. An explicit `NAN_API_KEY` takes precedence in gateway mode; direct
native mode retains the native credential precedence. An explicit
`--provider-base-url` requests nanh-managed routing even without the gateway.

`--model` selects the main agent's model. Otherwise an available native NaN
model default is preserved, including project settings, with nanh's default
used when no available native NaN default exists. Subagent model profiles remain
independent; other providers are not restricted from the picker.

Search uses the ordinary automatic, `--no-search` and `--force-search` policy.
A loaded native search tool takes precedence in automatic mode. NaN search still
requires an explicitly configured SearXNG backend; launching Gentle Shell does
not install one. `--context` is not yet supported for this launcher: configure
compaction in Gentle Shell's own settings. Native persistent setup through
`nanh config gentle-shell` is not provided.

See the [Gentle Shell qualification](canary/gentle-shell/README.md) for the pinned
contract probe and the limits of the initial evidence.

### Desktop app integrations

You can use NaN models in these desktop apps with a special configuration:

| Command | App | Available on |
| --- | --- | --- |
| `nanh zed` (`nanh zed-desktop`) | [Zed](https://zed.dev/) | macOS, Windows, and Linux |
| `nanh chatgpt-desktop` | [ChatGPT](https://openai.com/chatgpt/desktop/) | macOS, Windows, and Linux (preview) |
| `nanh claude-desktop` | [Claude](https://claude.ai/download) | macOS, Windows, and Linux beta |
| `nanh hermes-desktop` | [Hermes](https://hermes-agent.nousresearch.com/) | macOS, Windows, and Linux |
| `nanh pen` (`nanh pen-desktop`) | [Pen](https://www.pen.dev/) | macOS, Windows, and Linux |

These integrations are experimental. Hosted qualification covers Zed,
Codex, Claude and Hermes on Linux x64, macOS ARM64 and Windows x64, with three
complete sessions per cell. Pen remains deferred.

The [Desktop checker and automation](canary/desktop-check.md) provide daily
upstream detection, weekly full qualification and exact-binary release checks.
Release binaries include explicitly activated hosted test hooks. Publication
requires exact-binary Desktop qualification alongside the live CLI gate.
Desktop qualification reports do not publish to the compatibility feed automatically.

## Installation

### Pre-built release

On macOS or Linux, download and verify the latest release with the installer:

```sh
curl --proto '=https' --tlsv1.2 --fail --location --show-error \
  --connect-timeout 10 --max-time 120 \
  https://github.com/DavidLMS/nan-harness/releases/latest/download/install.sh | sh
```

On Windows PowerShell:

```powershell
irm https://github.com/DavidLMS/nan-harness/releases/latest/download/install.ps1 | iex
```

The installers verify the binary's SHA-256 checksum and version, then install
`nan-harness` and the `nanh` alias. `nanh` is the shorter alias for
`nan-harness`. Release binaries are currently published for:

- macOS: Apple Silicon and Intel
- Linux: ARM64 and x86_64 (musl)
- Windows: x86_64

Open a new terminal if the installer asks you to update `PATH`, then check the
installation:

```sh
nan-harness --version
nanh --help
```

### Build from source

The repository pins the required Rust toolchain in
[`rust-toolchain.toml`](rust-toolchain.toml). With Rustup installed:

```sh
git clone https://github.com/DavidLMS/nan-harness.git
cd nan-harness
cargo build --locked --release -p nan-harness-cli
```

The resulting binaries are the canonical `target/release/nan-harness` and its
shorter `nanh` alias at `target/release/nanh`.

## Credentials

If no API key is already available, the first interactive operation that needs
one asks for it with hidden input, verifies it against the NaN model catalog, and
saves it. You can also manage the saved credential explicitly:

```sh
nanh auth login
nanh auth status
nanh auth logout
```

nan-harness stores your saved NaN API key in your operating system's credential
store: Keychain on macOS, Credential Manager on Windows, or Secret Service on
Linux. If no store is available, it uses a private file and warns you.

For CI or advanced shell setups, set `NAN_API_KEY`:

```sh
export NAN_API_KEY="<your-NaN-api-key>"
```

This takes precedence over any saved key and is never copied into a harness
configuration.

## Recommended: run your harness through nan-harness

For everyday use, run `nanh <harness>`:

```sh
nanh claude
nanh codex --model qwen4-35b-a3b
nanh opencode --model deepseek-v4-flash
```

On each launch, nan-harness checks compatibility, discovers available NaN
models, prepares any required bridge, and supervises the harness without
changing its persistent provider configuration.

OpenCode 1 and 2 share `nanh opencode`. Use `--major 1` or `--major 2` to
select a generation explicitly; `nanh opencode2` is the V2 shortcut. These
explicit choices do not change the installation preference saved by the picker.
With both generations installed, the first interactive launch asks which to
use and remembers the executable. With only one installed, it uses that one.
Discovery checks the actual version, so an executable named `opencode` can be V2.

When neither generation is installed, NaN offers V2. Missing explicit generations
are installed into separate NaN-owned npm prefixes after the usual installation
confirmation, without replacing global OpenCode commands. Noninteractive launches
require an unambiguous installed executable; `--executable PATH` selects one
directly and must agree with an explicit generation.

V2 managed launches use a private server, preserving the user's shared service.
For scripts, use `nanh opencode2 -- run --format json "Your prompt"`; NaN supplies
the model and standalone flags. V1-only `--pure` and `--variant` flags are rejected.
See [generation behavior and qualification evidence](canary/OPENCODE.md).
`nanh config opencode2` manages the same persistent NaN provider as
`nanh config opencode`, using a private key-file reference compatible with both
generations. Removing that shared configuration removes NaN's setup for both.


To pass arguments to the harness itself, place `--` before them:

```sh
nanh codex --model qwen4-35b-a3b -- --full-auto
nanh claude -- --resume
```

When supported, nan-harness prints provider-reported input and output token
totals when the session ends. These are local figures, not estimates or
telemetry; incomplete sessions are marked as partial.

### Reasoning controls

Reasoning controls follow the selected NaN model, independently of whether the
model returns a reasoning trace. GLM 5.3 and GLM 5.3 Flash expose low, medium,
high and max. GLM 5.4 always reasons and exposes low, high and max. Qwen 3.6,
Gemma 4 and Claude Opus, Sonnet and Haiku 5.5 also allow explicit off. DeepSeek
V4 Flash and Qwen 3.8 Flash retain automatic reasoning without an adjustable
effort selector. MiMo and Qwen4 35B A3B keep a separate thinking switch. GPT 6.1
Sol, GPT 6.1 Terra and GPT 6 Astra expose low, medium, high and max with a
medium default; only GPT 6.1 Terra also allows off. Unknown discovered models
remain available with conservative capabilities.

The GPT models are served through NaN's Responses API. nan-harness's local
bridges and chat gateway translate each harness's requests and replies, so
every supported harness keeps its usual protocol. They are therefore
unavailable with `--no-chat-gateway`.

Native controls use each client's format. Codex's `xhigh` maps to NaN `max`.
Pi and Prime Agent before 0.10 include `/nan-reasoning auto|off|low|medium|high|max`;
`auto` omits the provider control, while `off` explicitly disables reasoning on
models that support it. The selection follows the model and session branch.
Native Pi thinking changes also update that intent.

Qwen Code 0.25.0 or later is required for its native capability mapping.
Some clients require an explicit model default. Qwen Code's configured effort
models start at high for Qwen, Gemma, GLM 5.4 and Claude 5.5, and at medium for
GLM 5.3; its MiMo thinking switch
starts enabled. DeepSeek Harness uses a separate NaN reasoning-controls route for Qwen/Gemma with a high default; the
original route remains available for existing session references. These are
client budgets with explicit effort levels. OMP keeps MiMo thinking enabled by
default; its native automatic setting uses that model default. Prime Agent
0.10 and later use native model configuration and thinking controls, retaining
the native initial effort. Search uses a native MCP server accessible through
`rlm.mcp`. Toggle models such as MiMo appear under `nan-thinking`; effort
and automatic models remain under `nan`. Older Prime versions retain the JavaScript extension and
`/nan-reasoning auto` for provider-auto behavior.

DeepSeek Harness requires 0.2.0-rc.2 or later. Persistent setup supports its
standard coding profiles; `sdk-minimal` is excluded. Profiles with additional
unknown bundles require a managed launch, which composes their effective native
configuration. DSH does not expose MiMo's separate thinking switch.

After updating nan-harness, run `nanh config <harness> --refresh` for a saved
native setup. A managed launch uses the current generated configuration directly.

### Session budgets and context targets

You can set a launch-wide admission budget and, for supported harnesses, a
native compaction target:

```sh
nanh codex --session-max-tokens 10000000 --context 150000
```

`--session-max-tokens` counts provider-reported input plus output tokens across
all inference requests in that launch, including requests made by auxiliary
models and compacting turns. It is enforced by the local coordinator when a
request is admitted. Requests already in flight can finish and may put the
observed total above the limit; an unverified response blocks later requests
instead of being treated as zero. The budget is not reset by compaction or
model changes, is private to the launch, and requires the chat gateway.

Once the limit is reached, the next inference request completes with a local
`nan-harness: session token budget reached.` notice showing the observed usage
and limit. Your conversation remains available, but subsequent inference
requests in that launch stay blocked. Start a new nan-harness launch with a
higher budget and resume the conversation to continue. The notice does not
consume tokens or count as an inference, and budget stops stay in local
diagnostics without generating error telemetry.

Requests requiring structured output, a mandatory tool call, or a permission
decision receive a non-retryable HTTP 400 before streaming instead of a text
notice. nan-harness never fabricates a tool result or permission decision.
Independent provider and accounting failures remain reportable.

`--context` is an approximate native compaction target, calculated from the
starting model's effective context window. It is supported by Claude Code,
Codex, OpenCode, Hermes, Pi, Prime Agent, OMP, Qwen Code, Kimi Code, Mistral
Vibe, Aider, Goose, Hermes Desktop and Zed. It is not supported by DeepSeek Harness,
OpenClaw, Cline, fx, ChatGPT Desktop, Claude Desktop or Pen Desktop; those
commands reject the option. The native harness may compact earlier to preserve
its own safety margin, and changing models can change the effective threshold.

Use `--dry-run` to inspect the requested budget and native context setting
without starting a process or consuming provider tokens. `--context` can be
used without the gateway; `--session-max-tokens` cannot be combined with
`--no-chat-gateway`.

For troubleshooting an OpenAI Chat Completions integration, bypass the local
gateway for one launch:

```sh
nanh pi --no-chat-gateway
```

The harness then receives the provider credential directly, and gateway-dependent
features are unavailable for that launch, including the GPT models.

### Model discovery fallback

Managed launches and configuration always query NaN for available models first.
If discovery fails because of a connection error, timeout, HTTP 408/429/5xx,
or an invalid or unusable catalog, nan-harness can use the last successful
catalog for the same provider URL and API credential. A warning reports why
the cache was used and how old it is. Authentication failures and other HTTP
errors still stop discovery. The cache does not expire; cached models may no
longer be available, and inference requests still require a working provider.

The private `model-cache/v1` directory lives under the nan-harness configuration
directory (including a `NAN_HARNESS_CONFIG_DIR` override). It stores model IDs
and the successful discovery timestamp, with a salted credential fingerprint
in the filename; API keys are not stored there. Model capabilities are derived
from the installed catalog. Successful discovery replaces the cached list;
failed discovery never replaces it. Removing this directory clears the cache.
`nanh doctor`, credential verification, and canary checks continue to query the
provider directly without using cached results.

## Run desktop apps through nan-harness

Run one of these commands to use NaN models in a desktop app:

```sh
nanh zed
nanh chatgpt-desktop
nanh claude-desktop
nanh hermes-desktop
nanh pen
```

Use `--dry-run` to preview the launch without reading your API key, changing
files, or opening the app. If a launch is interrupted, close the app and run the
same command with `--restore`.

- Zed receives a temporary NaN provider and restores its previous configuration
  after the app closes.
- ChatGPT uses a separate profile. It keeps login, history, cache and native
  preferences in that profile, and removes the temporary NaN connection when
  the app closes. `--debug` may print private app data.
- Claude restores your previous configuration after the app closes.
  `--show-auto` may print private request and response data from Auto mode.
- Hermes keeps conversations and local state in a separate `nan` profile.
  `--no-chat-gateway` skips the local gateway, so web search and the usage
  summary are not available. You can pass Hermes arguments after `--`.
- Pen receives a temporary `NaN` provider containing every text model available
  to the current account. The authenticated loopback gateway keeps the real key
  out of Pen, filters non-text models, and reports provider token usage. Pen must
  be fully quit before launch and reloads model changes only after a cold start.

On the first managed ChatGPT launch, complete any initial setup in the app.
Interactive launches wait until it connects, exits or you press Ctrl+C. Scripts
have a 15-second startup timeout. Use `--startup-timeout <SECONDS>` to set an
explicit limit of 1–86400 seconds in either mode.

## Web search

NaN web search is an optional SearXNG-backed feature. The backend is not
started or contacted until you explicitly configure one with
`nanh search setup`. The saved configuration contains only a validated
endpoint and mode; it does not contain a SearXNG credential. NaN's provider
credential remains in nan-harness, and a remote endpoint should be a SearXNG
instance you trust.

Choose one backend:

- `--local` installs and supervises a private loopback SearXNG instance on
  supported macOS, Linux, and Windows x64 targets. Python 3.11 or newer and
  `tar` must be on `PATH` (`python.exe` on Windows, `python3` elsewhere).
- `--docker` creates and manages an owned SearXNG container through Docker.
- `--url https://...` uses an HTTPS SearXNG endpoint managed elsewhere.

Setup verifies the selected endpoint before saving it. A remote URL is contacted
by that verification; `status` may re-probe a remote URL but never starts a
managed backend.

The lifecycle commands are explicit. `status --json` inspects state without
starting a backend, `disable` removes the saved endpoint while retaining a
managed backend, `update` updates a managed local or Docker backend, and
`remove` removes an owned local or Docker backend and the saved endpoint.

```sh
nanh search status --json
nanh search setup --local
nanh search setup --docker
nanh search setup --url https://search.example.test
nanh search disable
nanh search update
nanh search remove
```

Managed launches add NaN web search only when nan-harness does not find another
recognized search provider in the harness, project, or local search settings.
Existing search configuration is preserved. If the NaN fallback is selected
before a SearXNG backend is configured, a search request reports setup guidance;
the launch does not silently install or start SearXNG.

```sh
nanh claude                         # Use the automatic fallback
nanh claude --no-search             # Disable the NaN fallback
nanh cline --force-search           # Force NaN search
```

`--no-search` affects only the NaN fallback. `--force-search` is available for
every harness except Aider, which keeps its existing search behavior and reports
an error if NaN search is forced.

Native setup follows the same policy. A chosen `--force-search` or `--no-search`
is preserved on later `--refresh` runs unless you pass a new flag. Use
`nanh config --status` to inspect the stored policy.

Aider supports native model configuration but not the NaN web search fallback.

See the [SearXNG manual test runbook](docs/viability/searxng-manual-test.md) for
isolated configuration, backend lifecycle checks, and Windows executable notes.

Generate a safe system report when troubleshooting:

```sh
nanh doctor
nanh doctor --json
```

Use `nanh doctor --json` for a stable, shareable report.

Use `nanh doctor --offline` or `nanh doctor claude --offline` (also with
`--json`) to check locally without nan-harness network activity or credential-store
resolution. Offline doctor skips provider/model discovery, compatibility refresh,
update checks, telemetry uploads, and analytics. Skipped checks are informational;
actual local errors keep their usual behavior. Compatibility evidence comes from
the local cache or embedded registry and is not freshly verified. No model cache
is used. Bounded harness executable version probes still run; any activity of
those external executables is outside the offline guarantee.

Version and capability probes use a 30-second deadline and a 1 MiB combined
stdout/stderr limit per command, including transient executable-busy retries.
Timeout or overflow cancels collection and terminates the owned process group
or Windows job, with up to one additional second for direct-child cleanup.
These limits do not apply to harness sessions.

By default, the report checks the NaN API, model availability, supported harness
installations, managed native configurations, and telemetry status. It includes
available model IDs and capabilities. It excludes API keys, paths, prompts,
model output, and private configuration. This local diagnostic is separate from
telemetry, so review it before sharing it in a GitHub issue.
The JSON form has a stable schema, omits executable paths, and exits with a
failure status when it contains an actual error. Missing optional harnesses are
informational and do not make the command fail.
Managed configurations report `active`, `missing`, `changed`, `invalid`, or
`unreadable`. Missing or changed documents produce warnings; invalid or unreadable
documents produce errors without exposing their contents. JSON schema version 9
retains the `active` field as a compatibility projection of the configuration state
and includes separate deterministic and NaN Desktop checks for the current architecture.

Check one harness installation and its compatibility status in detail:

```sh
nanh doctor claude
nanh doctor claude --json
nanh doctor codex --executable /path/to/codex
nanh doctor zed --json
```

The detailed command includes the local executable path, so review it before
sharing. Its JSON form deliberately excludes that path and reports the last
version confirmed compatible with this nan-harness release plus the latest live
verification evidence. Newer command-line and desktop harness versions produce a warning and
continue without requiring an override. Versions
below the supported minimum require `--allow-unsupported`, while command-line
harness versions whose output cannot be parsed require `--allow-untested`:

```sh
nanh claude --allow-untested
nanh codex --allow-unsupported
```

Release builds refresh compatibility evidence for CLI and Desktop harnesses
without replacing nan-harness. Evidence is specific to the installed nan-harness
release; Desktop records also identify the platform and any bundled runtime.
If the feed is unavailable, launches use valid cached evidence or the embedded
registry. `NAN_NO_COMPATIBILITY_CHECK=1` disables automatic refresh.

Older Desktop clients need a one-time upgrade to support this feed. New evidence
can confirm compatibility with a newer harness, but protocol changes that require
an adapter fix still need a nan-harness release. See the
[compatibility feed reference](canary/compatibility-feed.md).

## Image generation

Hermes and OpenClaw use their native image tool with NaN. Choose the default
image model independently of the conversation's text model:

```sh
nanh hermes --image-model qwen-image-2.1
nanh openclaw --image-model qwen-image-2.1
nanh hermes --image
```

`--image-model` also enables images; no extra switch is needed. `--image` uses
Flux 2 Klein, and the existing `--force-image` name remains supported.
`--force-media --image-model qwen-image-2.1` enables speech and images together.

Ask the agent "Generate a realistic product photo with Qwen Image" or "Edit
this image with Flux" to select a model for that tool call. Omitting the model
uses the configured default. A per-call selection does not change that default.

| Model | Generate | Edit / references |
| --- | --- | --- |
| `flux-2-klein` | Yes | Yes, up to four references |
| `qwen-image-2.1` | Yes | No |

Qwen edits return an error directing the agent to Flux; the NaN plugin does not
silently switch models. OpenClaw's native tool uses provider-qualified names:
`nan-harness/flux-2-klein` and `nan-harness/qwen-image-2.1`.

To save the default for direct native launches, use
`nanh config hermes --image-model qwen-image-2.1` or the equivalent OpenClaw
command. Refresh preserves the selection; removal restores prior user settings.
Hermes's managed image plugin extends `image_generate` with a model parameter,
using its scoped tool override permission and retaining native reference
confinement and result delivery.

## Advanced: native setup

Use `nanh config <harness>` when another tool or integration needs to start a
supported harness directly instead of through nan-harness. It writes persistent
provider settings, copies the saved credential and a snapshot of the model
catalog. You must maintain those values yourself; the command only configures
the harness:

```sh
nanh config pi
pi
nanh config omp
omp
nanh config mimo
mimo
nanh config pi --status
nanh config pi --refresh
nanh config pi --remove
nanh config --status
nanh config --refresh-all
nanh config --remove-all --yes
```

Claude Code, Codex, and fx need nan-harness running because their NaN connection
depends on a local bridge or gateway. They cannot be prepared for standalone use
with `nanh config`.

### Run Hermes and Pen directly

Configure either app once:

```sh
nanh config hermes-desktop
nanh config pen
```

Use `--status`, `--refresh`, or `--remove` with either command.

After configuring Hermes, open it with:

```sh
hermes desktop
```

Open Pen normally after configuring it. Native setup copies your saved NaN
credential and a snapshot of the model catalog into the app. Direct launches do
not show usage summaries because nan-harness is not running.

Refresh a native configuration after changing your saved key or the NaN model
catalog.

## Maintenance and privacy

```sh
nanh update          # Update nan-harness
nanh auth status     # Show credential status
nanh telemetry on    # Enable anonymous telemetry
nanh telemetry off   # Disable anonymous telemetry
nanh uninstall       # Remove nan-harness and managed data
```

Update checks are automatic for interactive release binaries. Set
`NAN_NO_UPDATE_CHECK=1` to disable them.

Automatic checks and new installations offer the recommended release, the one
the maintainer has announced. `nanh update` asks for the newest published
release instead, so an explicit update can pick up a validated release before
it is recommended. Neither path ever downgrades an installation, and installing
a version explicitly does not subscribe it to unannounced releases.

Telemetry is off by default. When enabled, it sends sanitized diagnostics and
minimal usage data; it never includes prompts, model output, credentials, or
local paths. A model-specific diagnostic may include the NaN model ID. An
interactive error may still offer a one-time report when telemetry is off.

`nanh uninstall` asks for confirmation and stops if it would overwrite a
configuration changed after nan-harness created it. Use `nanh uninstall --yes`
only in non-interactive automation.

## Development

See [`CONTRIBUTING.md`](CONTRIBUTING.md) for the contributor workflow, focused
development loop, local quality gate, harness requirements, and release
preparation.

## License

The code in this repository is licensed under the
[Apache License 2.0](LICENSE). See [NOTICE.md](NOTICE.md) for the treatment of
third-party names, marks, and logos.

## Citation

If you use nan-harness in research or another project, please cite it using
[`CITATION.cff`](CITATION.cff).
