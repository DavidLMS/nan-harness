#!/usr/bin/env python3
"""Focused offline contracts for the hosted CLI execution pair."""

import importlib.util
from contextlib import redirect_stdout
import io
import json
import os
from pathlib import Path
import sys
import tempfile
from types import SimpleNamespace
import unittest
from unittest.mock import patch, Mock


ACTION_DIRECTORY = Path(__file__).resolve().parents[1] / "actions"
sys.path.insert(0, str(ACTION_DIRECTORY))

# The selector is workflow-owned and arrives from the parallel selector change;
# keep these execution tests independent of that interface branch.
# The hosted platform table is the single source of truth, so these tests load the
# real selector and only pin model resolution to keep them environment-independent.
def _load_selection():
    spec = importlib.util.spec_from_file_location("selection", ACTION_DIRECTORY / "selection.py")
    module = importlib.util.module_from_spec(spec)
    sys.modules["selection"] = module
    spec.loader.exec_module(module)
    return module


selection = _load_selection()
selection.resolve_model = lambda requested="", configured=None: requested or configured or "qwen3.6"


def load(name):
    spec = importlib.util.spec_from_file_location(name, ACTION_DIRECTORY / f"{name}.py")
    module = importlib.util.module_from_spec(spec)
    sys.modules[name] = module
    spec.loader.exec_module(module)
    return module


cell = load("cell")
cli_suite = load("cli-suite")


class CliExecutionTests(unittest.TestCase):
    def test_canonical_helper_preserves_selected_bytes_and_rejects_stale_or_linked_files(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            binary = root / "target-qualified-release"
            binary.write_bytes(b"exact selected release")
            helper_dir = cell.stage_selected_helper(root, binary)
            name = "nan-harness.exe" if os.name == "nt" else "nan-harness"
            helper = helper_dir / name
            self.assertEqual(cell.digest(helper), cell.digest(binary))
            self.assertEqual(cell.stage_selected_helper(root, binary), helper_dir)
            self.assertEqual(cell.shutil.which(name, path=str(helper_dir)), str(helper))
            helper.write_bytes(b"stale selected release")
            with self.assertRaisesRegex(RuntimeError, "differs"):
                cell.stage_selected_helper(root, binary)
            self.assertEqual(binary.read_bytes(), b"exact selected release")
            helper.unlink()
            try:
                helper.symlink_to(binary)
            except OSError:
                self.skipTest("native symlink creation unavailable")
            with self.assertRaisesRegex(RuntimeError, "regular file"):
                cell.stage_selected_helper(root, binary)
            self.assertEqual(binary.read_bytes(), b"exact selected release")

    def test_canonical_helper_precedes_host_path_after_cell_filtering(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            binary = root / "release"
            binary.write_bytes(b"selected")
            helper = cell.stage_selected_helper(root, binary)
            with patch.object(cell.subprocess, "run", return_value=SimpleNamespace(stdout="24.22.1")):
                environment = cell.cell_environment(root)
            self.assertEqual(environment["PATH"].split(os.pathsep)[0], str(helper))

    def test_conformance_and_live_require_matching_helper_before_launch(self):
        for stage, prior_count in (("conformance", 1), ("live", 2)):
            with self.subTest(stage=stage), tempfile.TemporaryDirectory() as temporary:
                root = Path(temporary)
                binary = root / "release"
                binary.write_bytes(b"selected")
                args = SimpleNamespace(directory=root, binary=binary, harness="kimi-code", stage=stage)
                state = {"nanHarness": {"sha256": cell.digest(binary)}, "harness": {"id": "kimi-code"},
                         "checks": [{}] * prior_count, "durationMilliseconds": 0}
                (root / "state.json").write_text(json.dumps(state))
                with patch.object(cell, stage, return_value=1) as launch:
                    cell.run(args)
                    launch.assert_called_once()
                helper = next((root / "nan-helper").iterdir())
                self.assertEqual(helper.read_bytes(), b"selected")
                helper.write_bytes(b"stale")
                (root / "state.json").write_text(json.dumps(state))
                with patch.object(cell, stage, return_value=1) as launch:
                    with self.assertRaisesRegex(RuntimeError, "differs"):
                        cell.run(args)
                    launch.assert_not_called()

    def test_cleanup_diagnostic_distinguishes_kill_and_wait_without_private_text(self):
        for operation, cause in [
            ("terminate-process-group", PermissionError(1, "PRIVATE process")),
            ("wait-child", cell.subprocess.TimeoutExpired("PRIVATE command", 10)),
        ]:
            with self.subTest(operation=operation), tempfile.TemporaryDirectory() as temporary:
                child = Mock(pid=123)
                child.wait.side_effect = cause if operation == "wait-child" else None
                with patch.object(cell, "terminate_process_tree", side_effect=cause if operation != "wait-child" else None):
                    with self.assertRaises(cell.CleanupError) as caught:
                        cell.finish_stage(child, None)
                args = SimpleNamespace(output=Path(temporary) / "report.json", stage="install")
                cell.write_cleanup_diagnostic(args, caught.exception)
                value = cell.read_cleanup_diagnostic(args.output)
                self.assertEqual(value["operation"], operation)
                self.assertEqual(value["errno"], 1 if operation == "terminate-process-group" else None)
                self.assertEqual(value["category"], "os-error" if operation == "terminate-process-group" else "timeout")
                self.assertNotIn("PRIVATE", json.dumps(value))
                self.assertFalse(args.output.exists())
                for key, bad in [("extra", "PRIVATE"), ("stage", []), ("operation", "PRIVATE"),
                                 ("errno", True), ("errno", 999), ("schemaVersion", True)]:
                    rejected = value | {key: bad}
                    cell.cleanup_diagnostic_path(args.output).write_text(json.dumps(rejected))
                    self.assertIsNone(cell.read_cleanup_diagnostic(args.output))

    def test_suite_forwards_only_the_fixed_validated_mimo_advisory(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            for name in ('nan', 'canary'):
                (root / name).write_bytes(b'synthetic executable')
            manifest = root / 'manifest.json'
            manifest.write_text(json.dumps({'harnesses': [dict(harness='mimo-code', version='0.1.16',
                system='linux', architecture='aarch64', source='github:XiaomiMiMo/MiMo-Code',
                package='', model='qwen3.6', ref='')]}))
            report = root / 'reports/linux-aarch64-mimo-code.json'
            argv = ['cli-suite.py', '--harnesses', 'mimo-code', '--mode', 'live', '--trigger', 'release',
                    '--tag', 'v0.1.27', '--model', 'qwen3.6', '--binary', str(root / 'nan'),
                    '--canary', str(root / 'canary'), '--directory', str(root / 'cells'),
                    '--output', str(root / 'reports'), '--run-id', 'run-1', '--system', 'linux',
                    '--architecture', 'aarch64', '--source-kind', 'release', '--source-sha', 'a' * 40,
                    '--nan-version', '0.1.27', '--manifest', str(manifest)]
            for detail in (cell.MIMO_SESSION_DETAIL, 'PRIVATE_MODEL_RESPONSE'):
                with self.subTest(recognized=detail == cell.MIMO_SESSION_DETAIL):
                    calls = []
                    def run(command, **kwargs):
                        calls.append(command[2])
                        self.assertEqual(kwargs['stdout'], cell.subprocess.DEVNULL)
                        self.assertEqual(kwargs['stderr'], cell.subprocess.DEVNULL)
                        if command[2] == 'report':
                            report.write_text(json.dumps(dict(outcome='passed',
                                harness={'id': 'mimo-code', 'version': '0.1.16'},
                                checks=[dict(name='live-tool', status='passed', detail=detail)])))
                        return SimpleNamespace(returncode=0)
                    output = io.StringIO()
                    with patch.object(sys, 'argv', argv), patch.object(cli_suite.subprocess, 'run', side_effect=run), redirect_stdout(output):
                        self.assertEqual(cli_suite.main(), 0)
                    self.assertEqual(calls, ['install', 'conformance', 'live', 'report'])
                    expected = '::warning::' + cell.MIMO_SESSION_DETAIL + '\n' if detail == cell.MIMO_SESSION_DETAIL else ''
                    self.assertEqual(output.getvalue(), expected)
                    self.assertNotIn('PRIVATE_', output.getvalue())

    def test_windows_installer_marker_exposes_only_closed_category(self):
        with tempfile.TemporaryDirectory() as temporary:
            marker = Path(temporary) / "installer-result.json"
            for category in ("network-dns", "gentle-go-missing", "gentle-go-old", "gentle-go-build", "PRIVATE_SENTINEL", ["permission"], None):
                marker.write_text(json.dumps({"schemaVersion": 2, "status": "failed",
                                              "diagnostic": {"processCategory": category}}))
                expected = ("windows-installer-" + category if isinstance(category, str) and
                            category in {"network-dns", "gentle-go-missing", "gentle-go-old", "gentle-go-build"}
                            else "unknown")
                self.assertEqual(cell.windows_install_failure(marker, "unknown"), expected)
                self.assertFalse(marker.exists())

    def test_windows_installer_distinguishes_missing_marker_and_launcher(self):
        with tempfile.TemporaryDirectory() as temporary:
            marker = Path(temporary) / "installer-result.json"
            self.assertEqual(cell.windows_install_failure(marker, "unknown"), "windows-installer-marker-missing")
            for value, expected in (({}, "marker-invalid"),
                                    ({"schemaVersion": 2, "status": "passed"}, "marker-passed"),
                                    ({"schemaVersion": 2, "status": "failed", "diagnostic": {
                                        "assetReason": "launcher-missing"}}, "launcher-missing"),
                                    ({"schemaVersion": 2, "status": "failed", "diagnostic": {
                                        "subphase": "download"}}, "download-failed")):
                marker.write_text(json.dumps(value))
                self.assertEqual(cell.windows_install_failure(marker, "unknown"), "windows-installer-" + expected)
                self.assertFalse(marker.exists())

    def test_windows_download_diagnostic_keeps_only_closed_http_status(self):
        with tempfile.TemporaryDirectory() as temporary:
            marker = Path(temporary) / 'installer-result.json'
            for status in (403, 404, 429, 502, 503, None, 'PRIVATE_URL', [502], True, 999):
                marker.write_text(json.dumps(dict(schemaVersion=2, status='failed',
                    diagnostic=dict(subphase='download', httpStatus=status, url='PRIVATE_URL'))))
                code = cell.windows_install_failure(marker, 'unknown')
                expected = (f'windows-installer-download-http-{status}'
                            if type(status) is int and status in cell.WINDOWS_DOWNLOAD_HTTP_STATUSES
                            else 'windows-installer-download-failed')
                self.assertEqual(code, expected)
                self.assertIn(code, cell.INSTALL_FAILURE_CODES)
                self.assertFalse(marker.exists())

    def test_windows_github_metadata_diagnostic_keeps_only_closed_http_status(self):
        with tempfile.TemporaryDirectory() as temporary:
            marker = Path(temporary) / 'installer-result.json'
            for status in (403, 429, 503, None, 'PRIVATE_URL', True, 999):
                marker.write_text(json.dumps(dict(schemaVersion=2, status='failed', reason='installer-failed',
                    diagnostic=dict(subphase='metadata', executable='github-api', httpStatus=status,
                                    url='PRIVATE_URL'))))
                code = cell.windows_install_failure(marker, 'diagnostic-unknown')
                expected = (f'windows-installer-github-metadata-http-{status}'
                            if type(status) is int and status in cell.WINDOWS_DOWNLOAD_HTTP_STATUSES
                            else 'windows-installer-github-metadata-failed')
                self.assertEqual(code, expected)
                self.assertIn(code, cell.INSTALL_FAILURE_CODES)
                self.assertFalse(marker.exists())
            for reason in ('expected-asset-missing', 'release-empty'):
                marker.write_text(json.dumps(dict(schemaVersion=2, status='failed', diagnostic=dict(
                    subphase='asset-selection', executable='github-api', assetReason=reason))))
                self.assertEqual(cell.windows_install_failure(marker, 'diagnostic-unknown'),
                                 'windows-installer-' + reason)
            # Official platform probes keep their own closed asset reasons.
            marker.write_text(json.dumps(dict(schemaVersion=2, status='failed', diagnostic=dict(
                subphase='metadata', executable='official-metadata', httpStatus=503,
                assetReason='metadata-request-failed'))))
            self.assertEqual(cell.windows_install_failure(marker, 'diagnostic-unknown'),
                             'windows-installer-metadata-request-failed')

    def test_windows_npm_marker_projects_closed_transient_categories(self):
        with tempfile.TemporaryDirectory() as temporary:
            marker = Path(temporary) / 'installer-result.json'
            for npm, expected in (('registry-timeout', 'network-timeout'), ('registry-dns', 'network-dns'),
                                  ('registry-connection', 'network-connection'), ('file-busy', 'file-busy'),
                                  ('permission', 'permission'), ('package-not-found', 'package-not-found'),
                                  ('npm-unknown', 'native-exit'), ('PRIVATE_SENTINEL', 'native-exit')):
                marker.write_text(json.dumps(dict(schemaVersion=2, status='failed', diagnostic=dict(
                    subphase='install', executable='npm-node', exitCode=1, npmCode=npm,
                    processReason='exit-nonzero'))))
                code = cell.windows_install_failure(marker, 'diagnostic-unknown')
                self.assertEqual(code, 'windows-installer-' + expected)
                self.assertIn(code, cell.INSTALL_FAILURE_CODES)

    def test_windows_installer_preserves_only_known_upstream_stages(self):
        with tempfile.TemporaryDirectory() as temporary:
            marker = Path(temporary) / "installer-result.json"
            for stage in ("uv", "PRIVATE_SENTINEL", ["uv"]):
                marker.write_text(json.dumps({"schemaVersion": 2, "status": "failed", "diagnostic": {
                    "processCategory": "installer-refused", "upstreamStage": stage}}))
                expected = "hermes-uv" if stage == "uv" else "installer-refused"
                self.assertEqual(cell.windows_install_failure(marker, "unknown"), "windows-installer-" + expected)
            marker.write_text(json.dumps({"schemaVersion": 2, "status": "failed", "diagnostic": {
                "processCategory": "permission", "upstreamStage": "python"}}))
            self.assertEqual(cell.windows_install_failure(marker, "unknown"),
                             "windows-installer-hermes-python-permission")

    def test_windows_hosted_install_and_live_use_native_batch_shell(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            args = SimpleNamespace(directory=root, binary=root / "nan-harness.exe",
                                   canary=root / "nan-harness-canary.exe", harness="codex",
                                   model="qwen3.6", harness_version="0.155.1")
            proxy = SimpleNamespace(name="nt", environ={"NAN_API_KEY": "synthetic"})
            def run(command, _directory, **_kwargs):
                self.assertEqual(command[0], "pwsh")
                self.assertIn("-NonInteractive", command)
                (root / "probe-result.json").write_text(json.dumps({
                    "schemaVersion": 2, "stage": "complete", "status": "passed",
                    "diagnostics": [], "exitCode": 0, "evidence": cell.CODEX_REASONING_EVIDENCE}))
                return 0
            with patch.object(cell, "os", proxy), \
                    patch.object(cell, "cell_environment", return_value={}), \
                    patch.object(cell, "private_command", side_effect=run):
                self.assertEqual(cell.installer_command("codex", "0.155.1")[0], "pwsh")
                self.assertEqual(cell.live(args, {}), cell.CheckResult(1, cell.CODEX_REASONING_DETAIL))

    def test_windows_cell_discovers_every_native_installer_destination(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            directory = root / "cell"
            bash = root / "git/usr/bin/bash.exe"
            bash.parent.mkdir(parents=True)
            bash.write_bytes(b"synthetic")
            proxy = SimpleNamespace(name="nt", environ=os.environ, pathsep=os.pathsep)
            def which(name, **_kwargs):
                return str(root / "git/cmd/git.exe") if name == "git.exe" else str(root / "node")
            with patch.object(cell, "os", proxy), patch.object(cell, "protect_private"), \
                    patch.object(cell.shutil, "which", side_effect=which), \
                    patch.object(cell.subprocess, "run", return_value=SimpleNamespace(stdout="24.22.1")):
                environment = cell.cell_environment(directory)
            paths = environment["PATH"].split(os.pathsep)
            for relative in ("bin", "hermes/bin", "home/.nan-harness-canary-venv/Scripts",
                             "home/.mimocode/bin", "home/.kimi-code/bin", "home/.local",
                             "home/AppData/Roaming/npm"):
                self.assertIn(str(directory / relative), paths)
            self.assertEqual(environment["HERMES_HOME"], str(directory / "hermes"))
            for name in ("NAN_HARNESS_GIT_BASH", "KIMI_SHELL_PATH", "KIMI_CLI_GIT_BASH_PATH"):
                self.assertEqual(environment[name], str(bash))

    def test_isolated_live_child_receives_only_explicit_provider_credential(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary) / "cell"
            with patch.dict(os.environ, {"NAN_API_KEY": "synthetic-provider-key"}), \
                    patch.object(cell.subprocess, "run", return_value=type(
                        "Result", (), {"stdout": "24.22.1"})()):
                environment = cell.cell_environment(root)
            self.assertEqual(environment["NAN_API_KEY"], "synthetic-provider-key")
            self.assertTrue(Path(environment["NAN_HARNESS_CONFIG_DIR"]).is_relative_to(root))
            for live in (False, True):
                expected = "synthetic-provider-key" if live else None
                code = cell.private_command([
                    sys.executable, "-c",
                    "import os,sys; sys.exit(0 if os.environ.get('NAN_API_KEY') == "
                    + repr(expected) + " else 1)",
                ], root, live=live, environment=environment, allow_failure=True)
                self.assertEqual(code, 0)

    @staticmethod
    def install_args(root):
        return type("Args", (), {
            "directory": root / "cell", "binary": root / "nan-harness",
            "harness": "openclaw", "harness_version": "1.2.3", "harness_ref": "",
        })()

    def test_source_identity_is_exact_and_private(self):
        self.assertEqual(cell.source_identity("a" * 40), "commit:" + "a" * 40)
        for value in ("A" * 40, "a" * 39, "a" * 41, "release"):
            with self.subTest(value=value), self.assertRaises(ValueError):
                cell.source_identity(value)

    def test_initial_state_binds_arm_identity_and_source(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            binary = root / "nan"
            binary.write_bytes(b"binary")
            args = type("Args", (), {
                "system": "linux", "architecture": "aarch64", "harness": "codex",
                "trigger": "manual", "run_id": "run-1", "model": "qwen3.6",
                "tag": "v1.2.3", "binary": binary, "source_sha": "b" * 40,
            })()
            with patch.object(cell.sys, "platform", "linux"), \
                    patch.object(cell.os, "uname", return_value=type("Uname", (), {"machine": "aarch64"})()), \
                    patch.object(cell.subprocess, "run", return_value=type("Result", (), {
                        "stdout": b"24.22.1\n"})()):
                state = cell.initial_state(args)
            self.assertEqual(state["environment"]["operatingSystem"], "linux")
            self.assertEqual(state["environment"]["architecture"], "aarch64")
            self.assertEqual(state["nanHarness"]["source"], "commit:" + "b" * 40)
            self.assertEqual(state["harness"]["id"], "codex")

    def test_initial_state_rejects_non_arm64_or_unsupported_system(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            binary = root / "nan"
            binary.write_bytes(b"binary")
            args = type("Args", (), {
                "system": "linux", "architecture": "x86_64", "harness": "codex",
                "trigger": "manual", "run_id": "run-1", "model": "qwen3.6",
                "tag": "v1.2.3", "binary": binary, "source_sha": "b" * 40,
            })()
            with patch.object(cell.sys, "platform", "linux"), \
                    patch.object(cell.os, "uname", return_value=type("Uname", (), {"machine": "x86_64"})()):
                with self.assertRaises(RuntimeError):
                    cell.initial_state(args)

    def test_install_reports_installer_failure_without_replacing_cleanup(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            args = self.install_args(root)
            state = {"harness": {"version": "unknown"}}
            with patch.object(cell, "private_command", side_effect=RuntimeError("private")), \
                    self.assertRaises(cell.InstallFailure) as error:
                cell.install(args, state)
            self.assertEqual(error.exception.phase, cell.INSTALLER_FAILURE_PHASE)
            with patch.object(cell, "private_command", side_effect=cell.CleanupError("cleanup")), \
                    self.assertRaises(cell.CleanupError):
                cell.install(args, state)

    def test_gentle_installer_classifies_only_expected_package_and_script(self):
        prefix = ("npm error code 1\n"
                  "npm error path /private/secret/node_modules/gentle-pi\n"
                  "npm error command failed\n"
                  "npm error command sh -c node scripts/install-gentle-ai.mjs\n")

        def classify(text, package="gentle-pi", status=1):
            return cell.classify_install_failure(io.BytesIO(text.encode()), status, package)

        for code, markers in cell.GENTLE_INSTALL_DIAGNOSTICS:
            for marker in markers:
                with self.subTest(code=code, marker=marker):
                    self.assertEqual(classify(prefix + "npm error " + marker + " secret-token"), code)
                    self.assertIn(code, cell.INSTALL_FAILURE_CODES)
        evidence = prefix + "npm error GENTLE_AI_DOWNLOAD_TIMEOUT secret-token"
        self.assertEqual(classify(evidence, status=-9), "signal-terminated")
        self.assertEqual(classify(evidence, package=None), "diagnostic-unknown")
        self.assertEqual(classify(evidence.replace("node_modules/gentle-pi", "node_modules/other")),
                         "diagnostic-unknown")
        self.assertEqual(classify(evidence.replace("install-gentle-ai.mjs", "unrelated.mjs")),
                         "diagnostic-unknown")
        self.assertEqual(classify(evidence + "\nnpm error EACCES"), "diagnostic-unknown")
        self.assertEqual(classify(prefix + "npm error private unrecognized failure"),
                         "npm-gentle-postinstall")

    def test_private_installer_capture_classifies_bounded_private_output(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary) / "cell"
            cell.ensure_private_directory(root)
            observed = []

            def capture(log, status):
                observed.append((cell.classify_install_failure(log, status), status))

            status = cell.private_command([
                sys.executable, "-c",
                "import sys; print('npm ERR! code EAI_AGAIN secret-token', file=sys.stderr); sys.exit(1)",
            ], root, allow_failure=True, diagnostic_callback=capture)
            self.assertEqual(status, 1)
            self.assertEqual(observed, [("npm-network", 1)])
            self.assertFalse(any(root.iterdir()))

            huge = io.BytesIO(("npm ERR! code EACCES secret-token " + "x" * cell.PRIVATE_DIAGNOSTIC_LIMIT).encode())
            self.assertEqual(cell.classify_install_failure(huge, 1), "npm-permission")
            self.assertEqual(cell.classify_install_failure(
                io.BytesIO(b"npm WARN EBADENGINE /tmp/e404/secret-token\nfatal: unrelated"), 1),
                "diagnostic-unknown")
            self.assertEqual(cell.classify_install_failure(
                io.BytesIO(b"npm WARN EBADENGINE\nnpm ERR! code E404"), 1),
                "npm-package-not-found")
            self.assertEqual(cell.classify_install_failure(
                io.BytesIO(b"npm error code ETARGET\nnpm error notarget private-package@private-version"), 1),
                "npm-package-not-found")
            self.assertEqual(cell.classify_install_failure(
                io.BytesIO(b"npm ERR! code E404\nnpm ERR! code EACCES"), 1),
                "diagnostic-unknown")
            self.assertEqual(cell.classify_install_failure(
                io.BytesIO(b"npm ERR! path /tmp/node_modules/openclaw\n"
                            b"npm ERR! command sh -c node scripts/postinstall-bundled-plugins.mjs"),
                1, "openclaw"), "npm-openclaw-postinstall")
            preinstall = (b"npm ERR! path /tmp/node_modules/openclaw\n"
                          b"npm ERR! command sh -c node scripts/preinstall-package-manager-warning.mjs\n"
                          b"npm ERR! [openclaw] error: this OpenClaw release requires Node >=24.15.0 <25.\n"
                          b"npm ERR! [openclaw] detected Node 24.14.0 (exec: /private/secret/node)\n")
            self.assertEqual(cell.classify_install_failure(io.BytesIO(preinstall), 1, "openclaw"),
                             "npm-openclaw-preinstall-runtime")
            self.assertEqual(cell.classify_install_failure(io.BytesIO(preinstall), -9, "openclaw"),
                             "npm-openclaw-preinstall-runtime-signal")
            self.assertEqual(cell.classify_install_failure(io.BytesIO(
                b"npm ERR! path /tmp/node_modules/openclaw\n"
                b"npm ERR! command sh -c node scripts/preinstall-package-manager-warning.mjs\n"
                b"npm ERR! [openclaw] error: could not remove the legacy package install guard: EACCES\n"),
                1, "openclaw"), "npm-openclaw-preinstall-legacy-guard")
            self.assertEqual(cell.classify_install_failure(io.BytesIO(
                b"npm ERR! path /tmp/node_modules/openclaw\n"
                b"npm ERR! command sh -c node scripts/preinstall-package-manager-warning.mjs\n"
                b"npm ERR! Error [ERR_MODULE_NOT_FOUND]: Cannot find module 'private'\n"),
                1, "openclaw"), "npm-openclaw-preinstall-module")
            self.assertEqual(cell.classify_install_failure(
                io.BytesIO(b"npm ERR! path /tmp/node_modules/@clack/core\n"
                            b"npm ERR! code 1\n"
                            b"npm ERR! command failed\n"
                            b"npm ERR! command sh -c node scripts/install.js"),
                1, "openclaw"), cell.dependency_failure_code("@clack/core", "sh", "exit"))
            self.assertEqual(cell.classify_install_failure(
                io.BytesIO(b"npm ERR! path /tmp/node_modules/openclaw-suffix\n"
                            b"npm ERR! command sh -c node scripts/postinstall-bundled-plugins.mjs"),
                1, "openclaw"), "diagnostic-unknown")
            self.assertEqual(cell.classify_install_failure(
                io.BytesIO(b"npm ERR! path /tmp/node_modules/@clack/core-suffix\n"
                            b"npm ERR! code 1\n"
                            b"npm ERR! command failed\n"
                            b"npm ERR! command sh -c node scripts/install.js"),
                1, "openclaw"), "diagnostic-unknown")
            self.assertEqual(cell.classify_install_failure(
                io.BytesIO(b"npm ERR! path /tmp/node_modules/other\n"
                            b"npm ERR! command sh -c node scripts/postinstall-bundled-plugins.mjs"),
                1, "openclaw"), "diagnostic-unknown")
            self.assertEqual(cell.classify_install_failure(
                io.BytesIO(b"npm ERR! path /tmp/node_modules/@clack/core\n"
                            b"npm ERR! code 1\n"
                            b"npm ERR! command failed\n"
                            b"npm ERR! command sh -c node scripts/install.js\n"
                            b"\n"
                            b"npm ERR! path /tmp/node_modules/tar\n"
                            b"npm ERR! command failed\n"
                            b"npm ERR! command sh -c node scripts/install.js"),
                1, "openclaw"), "diagnostic-unknown")
            self.assertEqual(cell.classify_install_failure(io.BytesIO(b"safe private output"), 1),
                             "diagnostic-unknown")
            self.assertEqual(cell.classify_install_failure(
                io.BytesIO(b"hosted Node runtime is missing\n"), 125),
                "hosted-node-missing")
            self.assertEqual(cell.classify_install_failure(
                io.BytesIO(b"hosted Node runtime version mismatch\n"), 125),
                "hosted-node-version-mismatch")
            self.assertEqual(cell.classify_install_failure(
                io.BytesIO(b"hosted npm runtime could not be found\n"), 125),
                "hosted-npm-missing")
            self.assertEqual(cell.classify_install_failure(
                io.BytesIO(b"npm ERR! path /tmp/node_modules/@clack/core\n"
                            b"npm ERR! code 1\n"
                            b"npm ERR! command failed\n"
                            b"npm ERR! command sh -c node scripts/install.js"),
                -9, "openclaw"), cell.dependency_failure_code("@clack/core", "sh", "signal"))
            self.assertEqual(cell.classify_install_failure(io.BytesIO(b"secret-token"), 0),
                             "diagnostic-unknown")
            self.assertEqual(cell.dependency_failure_code("@clack/core", "sh", "exit"),
                             "NH-CLI-DEP-S-CLACK-CORE-SH-EXIT")
            self.assertNotEqual(cell.dependency_failure_code("@clack/core", "sh", "exit"),
                                cell.dependency_failure_code("clack-core", "sh", "exit"))
            self.assertIsNone(cell.dependency_failure_code("@clack/core-suffix", "sh", "exit"))
            self.assertIsNone(cell.dependency_failure_code("@clack/core", "python", "exit"))
            all_codes = [cell.dependency_failure_code(package, executable, termination)
                         for package in cell.OPENCLAW_DEPENDENCIES
                         for executable in cell.DEPENDENCY_EXECUTABLES
                         for termination in cell.DEPENDENCY_TERMINATIONS]
            self.assertEqual(len(all_codes), len(set(all_codes)))
            self.assertTrue(all(code in cell.INSTALL_FAILURE_CODES for code in all_codes))

    def test_hosted_environment_retains_only_trusted_toolcache_runtime(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            runner_home = root / "runner-home"
            runtime_bin = runner_home / "hostedtoolcache/node/24.22.1/arm64/bin"
            arbitrary_bin = runner_home / "user-tools"
            runtime_bin.mkdir(parents=True)
            arbitrary_bin.mkdir()
            (runtime_bin / "node").write_text(
                "#!/bin/sh\nprintf '24.22.1\\n'\n")
            npm = runtime_bin / "npm"
            npm.write_text(
                "#!/bin/sh\n"
                "test \"$(node -p process.versions.node)\" = 24.22.1\n"
                "printf '%s\\n' \"$*\" > \"$NPM_TEST_ARGS\"\n")
            for executable in (runtime_bin / "node", npm):
                executable.chmod(0o755)
            (arbitrary_bin / "node").write_text("#!/bin/sh\nprintf '22.23.1\\n'\n")
            (arbitrary_bin / "node").chmod(0o755)
            directory = root / "cell"
            with patch.dict(os.environ, {
                "HOME": str(runner_home), "USERPROFILE": str(runner_home),
                "PATH": os.pathsep.join((str(runtime_bin), str(arbitrary_bin), "/usr/bin", "/bin")),
            }, clear=False):
                environment = cell.cell_environment(directory)
            filtered_path = environment["PATH"].split(os.pathsep)
            self.assertIn(str(runtime_bin.resolve()), filtered_path)
            self.assertNotIn(str(arbitrary_bin.resolve()), filtered_path)
            mimo = directory / "home/.mimocode/bin/mimo"
            mimo.parent.mkdir(parents=True)
            mimo.write_text("#!/bin/sh\nprintf '0.1.15\\n'\n")
            mimo.chmod(0o755)
            self.assertEqual(cell.shutil.which("mimo", path=environment["PATH"]), str(mimo))
            npm_args = root / "npm-args"
            environment["NPM_TEST_ARGS"] = str(npm_args)
            result = cell.subprocess.run(
                ["bash", str(ACTION_DIRECTORY.parent / "guest/install-harness.sh"), "codex", "1.2.3"],
                cwd=directory, env=environment, check=False,
                stdout=cell.subprocess.DEVNULL, stderr=cell.subprocess.DEVNULL)
            self.assertEqual(result.returncode, 0)
            self.assertEqual(npm_args.read_text().strip(), "install --global @openai/codex@1.2.3")

            npm.unlink()
            missing_npm = dict(environment)
            result = cell.subprocess.run(
                ["bash", str(ACTION_DIRECTORY.parent / "guest/install-harness.sh"), "codex", "1.2.3"],
                cwd=directory, env=missing_npm, check=False,
                stdout=cell.subprocess.DEVNULL, stderr=cell.subprocess.PIPE, text=True)
            self.assertEqual(result.returncode, 125)
            self.assertIn("hosted npm runtime could not be found", result.stderr)
            npm.write_text(
                "#!/bin/sh\n"
                "test \"$(node -p process.versions.node)\" = 24.22.1\n"
                "printf '%s\\n' \"$*\" > \"$NPM_TEST_ARGS\"\n")
            npm.chmod(0o755)

            missing_node = dict(environment)
            missing_node["PATH"] = os.pathsep.join(
                path for path in filtered_path if path != str(runtime_bin.resolve()))
            result = cell.subprocess.run(
                ["bash", str(ACTION_DIRECTORY.parent / "guest/install-harness.sh"), "codex", "1.2.3"],
                cwd=directory, env=missing_node, check=False,
                stdout=cell.subprocess.DEVNULL, stderr=cell.subprocess.PIPE, text=True)
            self.assertEqual(result.returncode, 125)
            self.assertIn("hosted Node runtime is missing", result.stderr)

            mismatch = dict(environment)
            mismatch["NAN_CANARY_EXPECTED_NODE_VERSION"] = "24.20.1"
            result = cell.subprocess.run(
                ["bash", str(ACTION_DIRECTORY.parent / "guest/install-harness.sh"), "codex", "1.2.3"],
                cwd=directory, env=mismatch, check=False,
                stdout=cell.subprocess.DEVNULL, stderr=cell.subprocess.PIPE, text=True)
            self.assertEqual(result.returncode, 125)
            self.assertIn("hosted Node runtime version mismatch", result.stderr)

    def test_install_distinguishes_doctor_exit_and_version_mismatch(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            args = self.install_args(root)
            state = {"harness": {"version": "unknown"}}
            with patch.object(cell, "private_command", side_effect=[None, RuntimeError("doctor")]), \
                    self.assertRaises(cell.InstallFailure) as error:
                cell.install(args, state)
            self.assertEqual(error.exception.phase, cell.DOCTOR_FAILURE_PHASE)

            def write_wrong_doctor(_command, _directory, output=None, **_kwargs):
                if output is not None:
                    output.write_text(json.dumps({"version": "9.9.9"}))

            with patch.object(cell, "private_command", side_effect=write_wrong_doctor), \
                    self.assertRaises(cell.InstallFailure) as error:
                cell.install(args, state)
            self.assertEqual(error.exception.phase, cell.DOCTOR_VERSION_FAILURE_PHASE)
            self.assertFalse((args.directory / "doctor.json").exists())

    def test_install_dependency_diagnostic_reaches_final_report(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            args = self.install_args(root)
            args.output = root / "report.json"
            args.stage = "install"
            args.trigger = "manual"
            args.model = "qwen3.6"
            args.canary = root / "canary"
            args.directory.mkdir()
            (args.directory / "state.json").write_text(json.dumps({
                "startedAt": cell.timestamp(), "durationMilliseconds": 0, "checks": [],
                "outcome": "passed",
            }))
            npm_failure = (b"npm ERR! path /private/node_modules/@clack/core\n"
                           b"npm ERR! code 1\n"
                           b"npm ERR! command failed\n"
                           b"npm ERR! command sh -c node scripts/install.js\n"
                           b"secret-token")

            def fake_private(command, _directory, diagnostic_callback=None, **_kwargs):
                if diagnostic_callback is not None:
                    diagnostic_callback(io.BytesIO(npm_failure), 1)
                    return 1
                return 0

            with patch.object(cell, "private_command", side_effect=fake_private), \
                    self.assertRaises(cell.InstallFailure) as error:
                cell.install(args, {"harness": {"version": "unknown"}})
            with patch.object(cell, "private_command", return_value=0):
                cell.failed_report(args, error.exception)
            report = json.loads(args.output.read_text())
            code = report["failure"]["code"]
            self.assertEqual(code, "NH-CLI-DEP-S-CLACK-CORE-SH-EXIT")
            self.assertNotIn("secret-token", args.output.read_text())

    def test_failed_install_report_keeps_closed_subphase(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            args = type("Args", (), {
                "directory": root / "cell", "output": root / "report.json", "stage": "install",
                "trigger": "manual", "model": "qwen3.6", "harness": "openclaw",
                "canary": root / "canary",
            })()
            args.directory.mkdir()
            (args.directory / "state.json").write_text(json.dumps({
                "startedAt": cell.timestamp(), "durationMilliseconds": 0, "checks": [],
                "outcome": "passed",
            }))
            with patch.object(cell, "private_command", return_value=0):
                cell.failed_report(args, cell.InstallFailure(cell.INSTALLER_FAILURE_PHASE, "npm-network"))
            report = json.loads(args.output.read_text())
            self.assertEqual(report["checks"][0]["name"], cell.INSTALLER_FAILURE_PHASE)
            self.assertEqual(report["failure"]["phase"], cell.INSTALLER_FAILURE_PHASE)
            self.assertEqual(report["failure"]["code"], "npm-network")

    def test_selected_harness_runs_only_requested_deterministic_stages_without_key(self):
        calls = []
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            binary = root / "nan"
            canary = root / "canary"
            binary.write_bytes(b"binary")
            canary.write_bytes(b"canary")
            manifest = root / "manifest.json"
            manifest.write_text(json.dumps({"harnesses": [{
                "harness": "codex", "version": "1.2.3", "system": "linux",
                "architecture": "aarch64", "source": "npm:@openai/codex",
                "package": "@openai/codex", "model": "qwen3.6", "ref": "",
            }]}))
            output = root / "reports"
            argv = ["cli-suite.py", "--harnesses", "codex", "--mode", "deterministic",
                    "--trigger", "manual", "--tag", "v1.2.3", "--model", "qwen3.6",
                    "--binary", str(binary), "--canary", str(canary), "--directory", str(root / "cells"),
                    "--output", str(output), "--run-id", "run-1", "--system", "linux",
                    "--architecture", "aarch64", "--source-kind", "branch", "--source-sha", "a" * 40,
                    "--nan-version", "1.2.3", "--manifest", str(manifest)]

            def run(command, **kwargs):
                calls.append((command, kwargs))
                return type("Result", (), {"returncode": 0})()

            with patch.object(sys, "argv", argv), patch.dict(os.environ, {"NAN_API_KEY": "secret"}), \
                    patch.object(cli_suite.subprocess, "run", side_effect=run):
                self.assertEqual(cli_suite.main(), 0)
            self.assertEqual(len(calls), 3)
            self.assertEqual({command[2] for command, _ in calls}, {"install", "conformance", "report"})
            self.assertTrue(all("--harness" in command and command[command.index("--harness") + 1] == "codex"
                                for command, _ in calls))
            self.assertTrue(all("NAN_API_KEY" not in kwargs["env"] for _, kwargs in calls))

            for codes, expected, attempts in (([1, 1, 1, 0, 0, 0], 0, 4),
                                               ([1, 1, 1, 1], 1, 4),
                                               ([3], 3, 1)):
                with self.subTest(codes=codes):
                    calls.clear()
                    results = iter(codes)
                    def retry_run(command, **kwargs):
                        calls.append((command, kwargs))
                        return type("Result", (), {"returncode": next(results)})()
                    with patch.object(sys, "argv", argv), \
                            patch.object(cli_suite.subprocess, "run", side_effect=retry_run), \
                            patch.object(cli_suite.time, "sleep") as sleep:
                        self.assertEqual(cli_suite.main(), expected)
                    self.assertEqual([call.args[0] for call in sleep.call_args_list],
                                     list(cli_suite.CELL_RETRY_DELAYS[:attempts - 1]) if expected != 3 else [])
                    installs = [cmd for cmd, _ in calls if cmd[2] == "install"]
                    self.assertEqual(len(installs), attempts)
                    self.assertEqual(len({cmd[cmd.index("--directory") + 1] for cmd in installs}), attempts)


    def test_live_mode_has_key_only_for_live_stage(self):
        calls = []
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            for name, data in (("nan", b"binary"), ("canary", b"canary")):
                (root / name).write_bytes(data)
            manifest = root / "manifest.json"
            manifest.write_text(json.dumps({"harnesses": [{
                "harness": "codex", "version": "1.2.3", "system": "linux",
                "architecture": "aarch64", "source": "npm:@openai/codex",
                "package": "@openai/codex", "model": "qwen3.6", "ref": "",
            }]}))
            argv = ["cli-suite.py", "--harnesses", "codex", "--mode", "live", "--trigger", "manual",
                    "--tag", "v1.2.3", "--model", "qwen3.6", "--binary", str(root / "nan"),
                    "--canary", str(root / "canary"), "--directory", str(root / "cells"),
                    "--output", str(root / "reports"), "--run-id", "run-1", "--system", "linux",
                    "--architecture", "aarch64", "--source-kind", "branch", "--source-sha", "a" * 40,
                    "--nan-version", "1.2.3", "--manifest", str(manifest)]

            def run(command, **kwargs):
                calls.append((command, kwargs))
                return type("Result", (), {"returncode": 0})()

            with patch.object(sys, "argv", argv), patch.dict(os.environ, {"NAN_API_KEY": "secret"}), \
                    patch.object(cli_suite.subprocess, "run", side_effect=run):
                self.assertEqual(cli_suite.main(), 0)
            self.assertEqual(len(calls), 4)
            for command, kwargs in calls:
                stage = command[2]
                self.assertEqual("NAN_API_KEY" in kwargs["env"], stage == "live")


if __name__ == "__main__":
    unittest.main()
