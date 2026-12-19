#!/usr/bin/env python3
"""Synthetic contracts for the guest live probe wrapper."""

from pathlib import Path
import json
import importlib.util
import os
import re
import stat
import subprocess
import tempfile
import unittest
from unittest import mock


ROOT = Path(__file__).resolve().parents[2]
PROBE = ROOT / "canary/guest/probe-harness.sh"
CELL_SPEC = importlib.util.spec_from_file_location("probe_cell_contract", ROOT / "canary/actions/cell.py")
CELL = importlib.util.module_from_spec(CELL_SPEC)
CELL_SPEC.loader.exec_module(CELL)
HARNESSES = (
    "claude-code", "codex", "mimo-code", "zcode", "opencode", "hermes", "pi", "omp", "prime-agent",
    "deepseek-harness", "openclaw", "cline", "qwen-code", "kimi-code", "mistral-vibe", "aider",
    "goose", "fx",
)


FAKE_NANH = r'''#!/usr/bin/env python3
import json
import os
import re
import sys
from pathlib import Path

args = sys.argv[1:]
if args and args[0] == "__media":
    if os.environ.get("NAN_CANARY_FAKE_MODE") == "media-" + args[1]:
        raise SystemExit(1)
    if "--output" in args:
        output = Path(args[args.index("--output") + 1])
        output.parent.mkdir(parents=True, exist_ok=True)
        output.write_bytes(b"synthetic media output")
    raise SystemExit(0)
model = args[args.index("--model") + 1]
with open(os.environ["NAN_CANARY_MODEL_LOG"], "a", encoding="utf-8") as log:
    log.write(model + "\n")
if "--dry-run" in args:
    if os.environ.get("NAN_CANARY_FAKE_MODE") == "media-plan":
        raise SystemExit(1)
    print(json.dumps({"media": ["nan-whisper", "nan-kokoro", "image_gen/nan_harness"]}))
    raise SystemExit(0)
if os.environ.get("NAN_CANARY_FAKE_MODE") == "providerfailure":
    print("synthetic secret should be redacted", file=sys.stderr)
    raise SystemExit(17)
if os.environ.get("NAN_CANARY_FAKE_MODE") == "fail-" + model:
    print("HTTP 402 synthetic secret should be redacted", file=sys.stderr)
    raise SystemExit(17)
if os.environ.get("NAN_CANARY_FAKE_MODE") == "quota-" + model:
    status = {"qwen3.8-flash": "quota-qwen38", "deepseek-v4-flash": "quota-deepseek-v4",
              "gpt-6.1-terra": "quota-gpt-6-1-terra"}[model]
    Path(os.environ["NAN_HARNESS_INTERNAL_CANARY_USAGE_FILE"]).write_text(json.dumps({"schemaVersion": 1, "status": status}))
    raise SystemExit(1)
subcommand = args[0]
if subcommand == "cline" and os.environ.get("CLINE_TRUST_WORKSPACE") != "1":
    raise SystemExit("Cline requires explicit trust for the disposable probe workspace")
if subcommand == "prime" and any(flag in args for flag in ("--extension", "--no-extensions", "--tools")):
    raise SystemExit("Prime Rust rejects legacy extension and tool flags")
if subcommand == "aider":
    Path("edit-target.txt").write_text("AIDER_CANARY_TOOL_OK\n", encoding="utf-8")
    if os.environ.get("NAN_CANARY_FAKE_MODE", "").startswith("aidercategory-stdout-nonempty"):
        print("synthetic private output")
if subcommand in {"codex", "hermes", "prime", "dsh", "zcode"} and os.environ.get("NAN_CANARY_FAKE_MODE") != "toolfailure":
    text = " ".join(args)
    match = re.search(r"(?:> '|> |create '|to ')(/[^ '\"]+)", text)
    if match:
        target = Path(match.group(1))
        value = {"codex": "NAN_CODEX_TOOL_OK", "hermes": "NAN_HERMES_TOOL_OK",
                 "prime": "NAN_PRIME_TOOL_OK", "dsh": "NAN_DEEPSEEK_TOOL_OK", "zcode": "NAN_ZCODE_TOOL_OK"}[subcommand]
        target.write_text(value + "\n", encoding="utf-8")
if subcommand == "openclaw":
    print('{')
    print('"meta":{"toolSummary":{"calls":1,"failures":0,"tools":["read"]}}')
    print('}')
    print("NAN_CANARY_OK")
elif os.environ.get("NAN_CANARY_FAKE_MODE") not in ("toolfailure", "mimopersisted", "mimopersistedbare"):
    outputs = {
        "claude": '{"name":"Read"}', "opencode": '{"tool":"read"}', "mimo": '{"tool":"read"}',
        "pi": '{"toolName":"read"}', "omp": '{"toolName":"read"}',
        "cline": "read_files", "qwen": '{"name":"read_file"}',
        "kimi": "Read", "vibe": '{"toolName":"file_system.read_file"}', "goose": '{"name":"shell"}',
    }
    if subcommand in outputs:
        print(outputs[subcommand])
    if subcommand == "fx":
        target = re.search(r"(/[^ ']+/read-target\.txt)", " ".join(args))
        print("Reading " + (target.group(1) if target else "synthetic target"))
    target = re.search(r"(/[^ ']+/read-target\.txt)", " ".join(args))
    if target:
        print(Path(target.group(1)).read_text(encoding="utf-8").strip())
    if not (subcommand == "aider" and
            (os.environ.get("NAN_CANARY_FAKE_MODE", "").startswith("aidercategory") or
             os.environ.get("NAN_CANARY_FAKE_MODE", "") == "aidercompletionmissing")):
        print("NAN_CANARY_OK")
if subcommand == "mimo" and os.environ.get("NAN_CANARY_FAKE_MODE") in ("mimopersisted", "mimopersistedbare"):
    import sqlite3
    database = Path(os.environ["MIMOCODE_HOME"]) / "data/mimocode.db"
    database.parent.mkdir(parents=True)
    marker = Path("read-target.txt").read_text().strip()
    native_message = '"' + args[-1].replace('"', '\\"') + '"' if " " in args[-1] else args[-1]
    if not sys.stdin.isatty():
        native_message += "\n"
    if os.environ.get("NAN_CANARY_FAKE_MODE") == "mimopersistedbare":
        native_message = args[-1]
    with sqlite3.connect(database) as connection:
        connection.execute("CREATE TABLE session (id TEXT, parent_id TEXT, directory TEXT)")
        connection.execute("CREATE TABLE message (id TEXT, session_id TEXT, agent_id TEXT, data TEXT, time_created INTEGER)")
        connection.execute("CREATE TABLE part (id TEXT, session_id TEXT, message_id TEXT, data TEXT)")
        connection.execute("INSERT INTO session VALUES (?,NULL,?)", ("PRIVATE_SESSION", os.getcwd()))
        for identity, value, created in (
            ("PRIVATE_USER", {"role": "user"}, 1),
            ("PRIVATE_ASSISTANT", {"role": "assistant", "parentID": "PRIVATE_USER", "time": {"created": 1, "completed": 2}, "finish": "stop"}, 2)):
            connection.execute("INSERT INTO message VALUES (?,?,?,?,?)", (identity, "PRIVATE_SESSION", "main", json.dumps(value), created))
        for identity, message, value in (
            ("PRIVATE_PROMPT", "PRIVATE_USER", {"type": "text", "text": native_message}),
            ("PRIVATE_TOOL", "PRIVATE_ASSISTANT", {"type": "tool", "tool": "read", "state": {"status": "completed", "input": {"file_path": str(Path.cwd() / "read-target.txt")}, "output": marker, "time": {"start": 1, "end": 2}}}),
            ("PRIVATE_REPLY", "PRIVATE_ASSISTANT", {"type": "text", "text": marker + "\nNAN_CANARY_OK"})):
            connection.execute("INSERT INTO part VALUES (?,?,?,?)", (identity, "PRIVATE_SESSION", message, json.dumps(value)))
usage = Path(os.environ["NAN_HARNESS_INTERNAL_CANARY_USAGE_FILE"])
usage.parent.mkdir(parents=True, exist_ok=True)
usage.write_text('{"schemaVersion":1,"status":"observed"}\n', encoding="utf-8")
if os.environ.get("NAN_CANARY_FAKE_MODE", "") not in {
        "aidercategory-stdout-empty-stderr-empty",
        "aidercategory-stdout-nonempty-stderr-empty"}:
    print("NaN usage (synthetic)", file=sys.stderr)
'''


FAKE_JQ = r'''#!/usr/bin/env python3
import json
import sys
path = sys.argv[-1]
value = json.loads(open(path, encoding="utf-8").read())
if "openclaw-output" in path:
    assert value["meta"]["toolSummary"] == {"calls": 1, "failures": 0, "tools": ["read"]}
elif "media-plan" in path:
    assert value["media"] == ["nan-whisper", "nan-kokoro", "image_gen/nan_harness"]
else:
    status = sys.argv[sys.argv.index("--arg") + 2] if "--arg" in sys.argv else "observed"
    assert value == {"schemaVersion": 1, "status": status}
'''


class ProbeHarnessTests(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.root = Path(self.temp.name)
        self.bin = self.root / "bin"
        self.bin.mkdir()
        self._script(self.bin / "nanh", FAKE_NANH)
        self._script(self.bin / "jq", FAKE_JQ)

    def tearDown(self):
        self.temp.cleanup()

    def _script(self, path, content):
        path.write_text(content, encoding="utf-8")
        path.chmod(0o700)

    def run_probe(self, harness, *, model="synthetic-model", mode="success", marker=True,
                  extra_path=None):
        marker_path = self.root / "probe-result.json"
        env = os.environ.copy()
        env.update({
            "PATH": str(self.bin) + ":" + (extra_path or "") + ":" + env["PATH"],
            "NAN_CANARY_NAN_COMMAND": str(self.bin / "nanh"),
            "NAN_CANARY_MODEL_LOG": str(self.root / "models.log"),
            "NAN_CANARY_FAKE_MODE": mode,
            "NAN_CANARY_REDACT_FAILURE_OUTPUT": "1",
            "NAN_CANARY_MEDIA_MODE": "weekly",
        })
        if model is not None:
            env["NAN_CANARY_MODEL"] = model
        if marker:
            env["NAN_CANARY_PROBE_RESULT"] = str(marker_path)
        result = subprocess.run(["bash", str(PROBE), harness], env=env, stdin=subprocess.DEVNULL,
                                capture_output=True, text=True, timeout=30)
        return result, marker_path

    def test_all_harnesses_pass_with_selected_model_and_closed_marker(self):
        expected_models = []
        for harness in HARNESSES:
            with self.subTest(harness=harness):
                result, marker = self.run_probe(harness)
                self.assertEqual(result.returncode, 0, result.stderr)
                expected = {"schemaVersion": 1, "stage": "complete", "status": "passed"}
                if harness == "codex":
                    expected["evidence"] = "codex-always-on-models-v3-ok-ok-ok"
                if harness in ("claude-code", "opencode"):
                    expected["evidence"] = "extra-gpt-terra-ok"
                self.assertEqual(json.loads(marker.read_text()), expected)
                self.assertEqual(CELL.probe_result(marker), expected)
                self.assertEqual(stat.S_IMODE(marker.stat().st_mode), stat.S_IWRITE | stat.S_IREAD)
                expected_models.append("synthetic-model")
                if harness == "codex":
                    expected_models.extend(["qwen3.8-flash", "deepseek-v4-flash", "gpt-6.1-terra"])
                if harness in ("claude-code", "opencode"):
                    expected_models.append("gpt-6.1-terra")
                if harness in ("hermes", "openclaw"):
                    expected_models.append("synthetic-model")
        self.assertEqual((self.root / "models.log").read_text().splitlines(), expected_models)

    def test_codex_live_reasoning_models_are_required_and_fail_closed(self):
        for model, stage in (("qwen3.8-flash", "codex-qwen38"), ("deepseek-v4-flash", "codex-deepseek-v4"),
                             ("gpt-6.1-terra", "codex-gpt-terra")):
            with self.subTest(model=model):
                result, marker = self.run_probe("codex", mode="fail-" + model)
                self.assertNotEqual(result.returncode, 0)
                self.assertEqual(CELL.probe_result(marker)["stage"], stage)
                self.assertNotIn("synthetic secret", result.stderr)

    def test_additional_gpt_model_is_required_and_fail_closed_for_bridged_harnesses(self):
        for harness in ("claude-code", "opencode"):
            with self.subTest(harness=harness):
                result, marker = self.run_probe(harness, mode="fail-gpt-6.1-terra")
                self.assertNotEqual(result.returncode, 0)
                self.assertEqual(CELL.probe_result(marker)["stage"], "extra-gpt-terra")
                self.assertNotIn("synthetic secret", result.stderr)

    def test_gpt_quota_is_reported_without_claiming_a_completed_tool_check(self):
        for harness in ("claude-code", "opencode"):
            with self.subTest(harness=harness):
                result, marker = self.run_probe(harness, mode="quota-gpt-6.1-terra")
                self.assertEqual(result.returncode, 0, result.stderr)
                self.assertEqual(CELL.probe_result(marker)["evidence"], "extra-gpt-terra-quota")
                self.assertEqual(CELL.probe_result(marker)["stage"], "complete")
                self.assertIn("402", CELL.EXTRA_MODEL_DETAILS["extra-gpt-terra-quota"])

    def test_codex_quota_is_reported_without_claiming_a_completed_tool_check(self):
        for model, evidence in (("qwen3.8-flash", "codex-always-on-models-v3-quota-ok-ok"),
                                ("deepseek-v4-flash", "codex-always-on-models-v3-ok-quota-ok"),
                                ("gpt-6.1-terra", "codex-always-on-models-v3-ok-ok-quota")):
            with self.subTest(model=model):
                result, marker = self.run_probe("codex", model="qwen3.6", mode="quota-" + model)
                self.assertEqual(result.returncode, 0, result.stderr)
                self.assertEqual(CELL.probe_result(marker)["evidence"], evidence)
                self.assertIn("402", CELL.CODEX_REASONING_DETAILS[evidence])

    def test_codex_does_not_repeat_the_selected_reasoning_model(self):
        for model, others in (("qwen3.8-flash", ["deepseek-v4-flash", "gpt-6.1-terra"]),
                              ("deepseek-v4-flash", ["qwen3.8-flash", "gpt-6.1-terra"]),
                              ("gpt-6.1-terra", ["qwen3.8-flash", "deepseek-v4-flash"])):
            with self.subTest(model=model):
                (self.root / "models.log").unlink(missing_ok=True)
                result, _ = self.run_probe("codex", model=model)
                self.assertEqual(result.returncode, 0, result.stderr)
                self.assertEqual((self.root / "models.log").read_text().splitlines(), [model, *others])

    def test_failures_close_at_failing_stage_without_raw_output(self):
        for mode, stage in (("providerfailure", "harness-run"), ("toolfailure", "tool-evidence"),
                            ("aidercompletionmissing", "completion-marker")):
            with self.subTest(mode=mode):
                harness = "aider" if mode == "aidercompletionmissing" else "claude-code"
                result, marker = self.run_probe(harness, mode=mode)
                self.assertNotEqual(result.returncode, 0)
                self.assertEqual(json.loads(marker.read_text())["stage"], stage)
                self.assertEqual(json.loads(marker.read_text())["status"], "failed")
                self.assertNotIn("synthetic secret", result.stderr)

    def test_mimo_observation_keeps_original_failure_and_closed_capture_facts(self):
        destination = self.root / "mimo-observation.json"
        with mock.patch.dict(os.environ, {"NAN_CANARY_MIMO_OBSERVATION": str(destination)}):
            result, marker = self.run_probe("mimo-code", mode="toolfailure")
        self.assertEqual(result.returncode, 1)
        self.assertEqual(CELL.probe_result(marker), {"schemaVersion": 1, "stage": "tool-evidence", "status": "failed",
                                                   "diagnostic": "mimo-console-tool-evidence-missing"})
        value = json.loads(destination.read_text())
        self.assertEqual(value["stage"], "tool-evidence")
        self.assertEqual(value["stdout"]["status"], "empty")
        self.assertEqual(value["stderr"]["status"], "invalid")
        self.assertEqual(value["usage"], "observed")
        self.assertNotIn("synthetic", destination.read_text())
        self.assertEqual(stat.S_IMODE(destination.stat().st_mode), 0o600)
        destination.unlink()
        # Observation failure cannot change the original verdict or leak captures.
        with mock.patch.dict(os.environ, {"NAN_CANARY_MIMO_OBSERVATION": str(self.root / "absent" / "output")}):
            result, marker = self.run_probe("mimo-code", mode="toolfailure")
        self.assertEqual(result.returncode, 1)
        self.assertEqual(CELL.probe_result(marker)["stage"], "tool-evidence")
        self.assertNotIn("synthetic secret", result.stderr)
        with mock.patch.dict(os.environ, {"NAN_CANARY_MIMO_OBSERVATION": str(destination)}):
            result, marker = self.run_probe("mimo-code")
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual(CELL.probe_result(marker)["status"], "passed")
        value = json.loads(destination.read_text())
        self.assertEqual(value["stdout"]["status"], "invalid")
        self.assertTrue(value["stdout"]["readMarker"])
        self.assertTrue(value["stdout"]["completionMarker"])

    def test_persisted_mimo_read_and_answer_do_not_replace_missing_output_evidence(self):
        destination = self.root / "native-session-observation.json"
        with mock.patch.dict(os.environ, {"NAN_CANARY_MIMO_OBSERVATION": str(destination),
                                          "MIMOCODE_DB": "", "MIMOCODE_DISABLE_CHANNEL_DB": ""}):
            result, marker = self.run_probe("mimo-code", mode="mimopersisted")
        self.assertEqual(result.returncode, 1)
        self.assertEqual(CELL.probe_result(marker)["stage"], "tool-evidence")
        value = json.loads(destination.read_text())
        self.assertEqual(CELL.read_observation(destination), value)
        self.assertEqual(value["schemaVersion"], 2)
        self.assertEqual(value["stdout"]["status"], "empty")
        trajectory = value["trajectory"]
        self.assertEqual((trajectory["status"], trajectory["reason"]), ("observed", None))
        self.assertEqual(trajectory["mainUsers"], 1)
        self.assertEqual(trajectory["completedReadTools"], 1)
        self.assertTrue(all(trajectory[key] for key in ("readOutputMarker", "finalAssistantComplete",
                                                       "finalReadMarker", "finalCompletionMarker")))
        for private in ("PRIVATE", "NAN_CANARY_READ_", "NAN_CANARY_OK", "read-target.txt"):
            self.assertNotIn(private, destination.read_text())
        destination.unlink()
        with mock.patch.dict(os.environ, {"NAN_CANARY_MIMO_OBSERVATION": str(destination),
                                          "MIMOCODE_DB": "", "MIMOCODE_DISABLE_CHANNEL_DB": ""}):
            result, marker = self.run_probe("mimo-code", mode="mimopersistedbare")
        self.assertEqual((result.returncode, CELL.probe_result(marker)["stage"]), (1, "tool-evidence"))
        trajectory = json.loads(destination.read_text())["trajectory"]
        self.assertEqual((trajectory["status"], trajectory["reason"]), ("unavailable", "session-unbound"))
        self.assertIsNone(trajectory["completedReadTools"])

    def test_mimo_live_callback_observes_before_cleanup_without_changing_verdict(self):
        cell_root = self.root / "mimo-cell"
        cell_root.mkdir()
        args = type("Args", (), {"directory": cell_root, "binary": self.bin / "nanh",
                                  "harness": "mimo-code", "model": "qwen3.6"})()
        observed = []
        with mock.patch.dict(os.environ, {"NAN_API_KEY": "synthetic-provider-key", "NAN_CANARY_FAKE_MODE": "toolfailure",
                                          "NAN_CANARY_MODEL_LOG": str(self.root / "models.log")}):
            with self.assertRaises(CELL.ProbeFailure) as failure:
                CELL.live(args, {}, observe=observed.append)
        self.assertEqual((failure.exception.stage, failure.exception.status), ("tool-evidence", 1))
        self.assertEqual(len(observed), 1)
        self.assertEqual(observed[0]["usage"], "observed")
        self.assertFalse((cell_root / "mimo-live-observation.private.json").exists())
        self.assertFalse((cell_root / "probe-result.json").exists())
        self.assertFalse(list(cell_root.rglob("harness-output.txt")))

    def test_mimo_native_evidence_qualifies_empty_stdout_and_retains_the_limitation(self):
        for index, version in enumerate(('0.1.16', '0.1.17')):
            cell_root = self.root / ('mimo-cell-' + version)
            cell_root.mkdir()
            args = type('Args', (), {'directory': cell_root, 'binary': self.bin / 'nanh',
                                     'harness': 'mimo-code', 'model': 'qwen3.6', 'harness_version': version})()
            with mock.patch.dict(os.environ, {'NAN_API_KEY': 'synthetic-key', 'NAN_CANARY_FAKE_MODE': 'mimopersisted',
                                             'NAN_CANARY_MODEL_LOG': str(self.root / 'models.log'),
                                             'MIMOCODE_DB': '', 'MIMOCODE_DISABLE_CHANNEL_DB': ''}):
                observed = []
                result = CELL.live(args, {}, observe=observed.append)
            self.assertEqual(len(observed), 1)
            self.assertEqual(observed[0]["trajectory"]["status"], "observed")
            self.assertEqual(result, CELL.CheckResult(1, CELL.MIMO_DETAIL_BY_EVIDENCE[CELL.MIMO_EVIDENCE_BY_VERSION[version]]))
            self.assertIn('stdout was empty', result.detail)
            self.assertFalse((cell_root / 'probe-result.json').exists())
            self.assertEqual((self.root / 'models.log').read_text().splitlines(), ['qwen3.6'] * (index + 1))

    def test_mimo_native_evidence_never_uses_other_versions_or_unbound_prompts(self):
        for version, mode in (('0.1.15', 'mimopersisted'), ('0.1.18', 'mimopersisted'),
                              ('0.1.16', 'mimopersistedbare'), ('0.1.16', 'toolfailure'),
                              ('0.1.17', 'mimopersistedbare'), ('0.1.17', 'toolfailure'),
                              ('', 'mimopersisted')):
            with self.subTest(version=version, mode=mode):
                cell_root = self.root / 'mimo-cell'
                cell_root.mkdir(exist_ok=True)
                args = type('Args', (), {'directory': cell_root, 'binary': self.bin / 'nanh',
                                         'harness': 'mimo-code', 'model': 'qwen3.6', 'harness_version': version})()
                with mock.patch.dict(os.environ, {'NAN_API_KEY': 'synthetic-key', 'NAN_CANARY_FAKE_MODE': mode,
                                                 'NAN_CANARY_MODEL_LOG': str(self.root / 'models.log'),
                                                 'NAN_CANARY_MIMO_SESSION_EVIDENCE': '0.1.16',
                                                 'MIMOCODE_DB': '', 'MIMOCODE_DISABLE_CHANNEL_DB': ''}):
                    with self.assertRaises(CELL.ProbeFailure) as failure:
                        CELL.live(args, {})
                expected = ("mimo-native-session-unverified" if version in CELL.MIMO_EVIDENCE_BY_VERSION
                            else "mimo-console-tool-evidence-missing")
                self.assertEqual(failure.exception.diagnostic, expected)

    def test_native_session_receipt_must_match_the_installed_version(self):
        cell_root = self.root / 'mimo-cell'
        cell_root.mkdir()
        args = type('Args', (), {'directory': cell_root, 'binary': self.bin / 'nanh',
                                 'harness': 'mimo-code', 'model': 'qwen3.6', 'harness_version': '0.1.17'})()
        def forged_receipt(*_args, **_kwargs):
            (cell_root / 'probe-result.json').write_text(json.dumps(dict(
                schemaVersion=1, stage='complete', status='passed', evidence=CELL.MIMO_SESSION_EVIDENCE)))
            return 0
        with mock.patch.dict(os.environ, {'NAN_API_KEY': 'synthetic-key'}), \
                mock.patch.object(CELL, 'private_command', side_effect=forged_receipt):
            with self.assertRaises(CELL.ProbeFailure) as failure:
                CELL.live(args, {})
        self.assertEqual(failure.exception.stage, 'marker-missing')

    def test_native_evidence_detail_survives_the_live_stage_report(self):
        directory = self.root / 'report-cell'
        directory.mkdir()
        binary = self.bin / 'nanh'
        state = dict(nanHarness={'sha256': CELL.digest(binary)}, harness={'id': 'mimo-code'},
                     checks=[{'name': 'install-and-diagnose'}, {'name': 'deterministic-conformance'}],
                     durationMilliseconds=0)
        (directory / 'state.json').write_text(json.dumps(state))
        args = type('Args', (), {'directory': directory, 'binary': binary, 'stage': 'live',
                                 'harness': 'mimo-code'})()
        with mock.patch.object(CELL, 'live', return_value=CELL.CheckResult(1, CELL.MIMO_SESSION_DETAIL)):
            CELL.run(args)
        report = json.loads((directory / 'state.json').read_text())
        self.assertEqual(report['checks'][-1]['detail'], CELL.MIMO_SESSION_DETAIL)
        self.assertEqual(report['checks'][-1]['attempts'], 1)
        self.assertEqual(report['checks'][-1]['status'], 'passed')

    def test_native_evidence_marker_rejects_unknown_or_failed_receipts(self):
        path = self.root / 'marker.json'
        base = dict(schemaVersion=1, stage='complete', status='passed', evidence=CELL.MIMO_SESSION_EVIDENCE)
        path.write_text(json.dumps(base))
        self.assertEqual(CELL.probe_result(path), base)
        for change in ({'evidence': 'PRIVATE'}, {'status': 'failed', 'stage': 'tool-evidence'},
                       {'diagnostic': next(iter(CELL.PROBE_DIAGNOSTICS))}):
            path.write_text(json.dumps(base | change))
            self.assertIsNone(CELL.probe_result(path))

    def test_native_evidence_does_not_bypass_nonempty_output_usage_or_process_failures(self):
        cases = (
            ('print("nonempty malformed output")', 'tool-evidence'),
            ('raise SystemExit(17)', 'harness-run'),
            ('os.environ["NAN_HARNESS_INTERNAL_CANARY_USAGE_FILE"] += ".missing"', 'usage-evidence'),
        )
        for injected, stage in cases:
            with self.subTest(stage=stage):
                self._script(self.bin / 'nanh', FAKE_NANH.replace('usage = Path(', injected + '\nusage = Path('))
                with mock.patch.dict(os.environ, {'NAN_CANARY_MIMO_SESSION_EVIDENCE': '0.1.16',
                                                 'MIMOCODE_DB': '', 'MIMOCODE_DISABLE_CHANNEL_DB': ''}):
                    result, marker = self.run_probe('mimo-code', mode='mimopersisted')
                self.assertNotEqual(result.returncode, 0)
                self.assertEqual(CELL.probe_result(marker)['stage'], stage)
                self.assertNotIn('evidence', CELL.probe_result(marker))

    def test_media_failures_identify_the_operation(self):
        for harness in ("hermes", "openclaw"):
            for stage in ("media-plan", "media-tts", "media-stt", "media-image"):
                with self.subTest(harness=harness, stage=stage):
                    result, marker = self.run_probe(harness, mode=stage)
                    self.assertNotEqual(result.returncode, 0)
                    self.assertEqual(CELL.probe_result(marker)["stage"], stage)
                    self.assertIn(stage, CELL.WINDOWS_PROBE_STAGES)

    def test_aider_completion_failure_reports_safe_fixed_diagnostic(self):
        result, marker = self.run_probe("aider", mode="aidercompletionmissing")
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("aider-completion-marker-stdout-empty-stderr-nonempty", result.stderr)
        self.assertEqual(json.loads(marker.read_text())["diagnostic"],
                         "aider-completion-marker-stdout-empty-stderr-nonempty")

    def test_probe_diagnostics_are_closed_and_legacy_markers_remain_valid(self):
        valid = tuple(CELL.PROBE_DIAGNOSTICS)
        for diagnostic in valid:
            marker = self.root / (diagnostic + ".json")
            stage = "tool-evidence" if diagnostic in CELL.MIMO_PROBE_DIAGNOSTICS else "completion-marker"
            marker.write_text(json.dumps({"schemaVersion": 1, "stage": stage,
                                          "status": "failed", "diagnostic": diagnostic}))
            self.assertEqual(CELL.probe_result(marker)["diagnostic"], diagnostic)
        malformed = self.root / "malformed.json"
        malformed.write_text(json.dumps({"schemaVersion": 1, "stage": "completion-marker",
                                         "status": "failed", "diagnostic": "secret-fragment"}))
        self.assertIsNone(CELL.probe_result(malformed))
        legacy = self.root / "legacy.json"
        legacy.write_text(json.dumps({"schemaVersion": 1, "stage": "completion-marker",
                                      "status": "failed"}))
        self.assertEqual(CELL.probe_result(legacy)["status"], "failed")
        for missing in ("schemaVersion", "stage", "status"):
            incomplete = {"schemaVersion": 1, "stage": "completion-marker", "status": "failed"}
            incomplete.pop(missing)
            legacy.write_text(json.dumps(incomplete))
            self.assertIsNone(CELL.probe_result(legacy))
        for malformed in (
            {"schemaVersion": 1, "stage": [], "status": "failed"},
            {"schemaVersion": 1, "stage": "completion-marker", "status": {}},
            {"schemaVersion": 1, "stage": "completion-marker", "status": "failed", "diagnostic": {}},
        ):
            legacy.write_text(json.dumps(malformed))
            self.assertIsNone(CELL.probe_result(legacy))

    def test_cleanup_failure_has_priority(self):
        rm = self.bin / "rm"
        self._script(rm, "#!/usr/bin/env bash\nexit 1\n")
        sleep = self.bin / "sleep"
        self._script(sleep, "#!/usr/bin/env bash\nexit 0\n")
        result, marker = self.run_probe("claude-code", extra_path=str(self.bin))
        self.assertNotEqual(result.returncode, 0)
        self.assertEqual(json.loads(marker.read_text())["stage"], "cleanup")

    def test_shell_cleanup_failure_after_aider_diagnostic_discards_diagnostic(self):
        rm = self.bin / "rm"
        self._script(rm, "#!/usr/bin/env bash\nexit 1\n")
        sleep = self.bin / "sleep"
        self._script(sleep, "#!/usr/bin/env bash\nexit 0\n")
        result, marker = self.run_probe("aider", mode="aidercompletionmissing",
                                        extra_path=str(self.bin))
        self.assertNotEqual(result.returncode, 0)
        value = json.loads(marker.read_text())
        self.assertEqual(value, {"schemaVersion": 1, "stage": "cleanup", "status": "failed"})

    def test_marker_write_failure_fails_without_marker(self):
        missing_parent = self.root / "missing" / "probe-result.json"
        result, marker = self.run_probe("claude-code")
        marker.unlink()
        env = os.environ.copy()
        env.update({"PATH": str(self.bin) + ":" + env["PATH"],
                    "NAN_CANARY_NAN_COMMAND": str(self.bin / "nanh"),
                    "NAN_CANARY_MODEL_LOG": str(self.root / "models.log"),
                    "NAN_CANARY_PROBE_RESULT": str(missing_parent)})
        failed = subprocess.run(["bash", str(PROBE), "claude-code"], env=env,
                                capture_output=True, text=True, timeout=30)
        self.assertNotEqual(failed.returncode, 0)
        self.assertFalse(missing_parent.exists())

        self._script(self.bin / "mv", "#!/usr/bin/env bash\nexit 1\n")
        result, marker = self.run_probe("claude-code")
        self.assertNotEqual(result.returncode, 0)
        self.assertFalse(marker.exists())
        self.assertEqual(list(self.root.glob(".probe-result.*")), [])

    def test_hosted_path_keeps_incoming_tools_without_legacy_overrides(self):
        path_log = self.root / "path.log"
        self._script(self.bin / "nanh", FAKE_NANH.replace(
            'args = sys.argv[1:]',
            'args = sys.argv[1:]\nPath(os.environ["NAN_CANARY_PATH_LOG"]).write_text(os.environ["PATH"], encoding="utf-8")'))
        env = os.environ.copy()
        env.update({"PATH": str(self.bin) + ":trusted-node:/usr/bin:/bin",
                    "NAN_CANARY_PATH_LOG": str(path_log),
                    "NAN_CANARY_NAN_COMMAND": str(self.bin / "nanh"),
                    "NAN_CANARY_MODEL_LOG": str(self.root / "models.log"),
                    "NAN_CANARY_HOSTED": "1"})
        result = subprocess.run(["/bin/bash", str(PROBE), "claude-code"], env=env,
                                capture_output=True, text=True, timeout=30)
        self.assertEqual(result.returncode, 0, result.stderr)
        path = path_log.read_text()
        self.assertIn("trusted-node", path)
        self.assertNotIn("/opt/homebrew/bin", path)
        self.assertNotIn("/usr/local/bin", path)

    def test_tart_path_retains_legacy_overrides(self):
        path_log = self.root / "path.log"
        self._script(self.bin / "nanh", FAKE_NANH.replace(
            'args = sys.argv[1:]',
            'args = sys.argv[1:]\nPath(os.environ["NAN_CANARY_PATH_LOG"]).write_text(os.environ["PATH"], encoding="utf-8")'))
        env = os.environ.copy()
        env.update({"PATH": str(self.bin) + ":trusted-node:/usr/bin:/bin",
                    "NAN_CANARY_PATH_LOG": str(path_log),
                    "NAN_CANARY_NAN_COMMAND": str(self.bin / "nanh"),
                    "NAN_CANARY_MODEL_LOG": str(self.root / "models.log")})
        result = subprocess.run(["/bin/bash", str(PROBE), "claude-code"], env=env,
                                capture_output=True, text=True, timeout=30)
        self.assertEqual(result.returncode, 0, result.stderr)
        path = path_log.read_text()
        self.assertIn("trusted-node", path)
        self.assertIn("/opt/homebrew/bin", path)
        self.assertIn("/usr/local/bin", path)

    def test_marker_is_optional_and_legacy_model_defaults_are_preserved(self):
        result, marker = self.run_probe("claude-code", model=None, marker=False)
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertFalse(marker.exists())
        self.assertEqual((self.root / "models.log").read_text().splitlines(), ["qwen4-35b-a3b", "gpt-6.1-terra"])

    def test_cell_live_preserves_probe_stage_and_exit_status_without_mocks(self):
        cell_root = self.root / "cell"
        cell_root.mkdir()
        fake_key = "synthetic-provider-key"
        env = os.environ.copy()
        env.update({"NAN_API_KEY": fake_key, "NAN_CANARY_FAKE_MODE": "providerfailure",
                    "NAN_CANARY_MODEL_LOG": str(self.root / "models.log")})
        fake = self.bin / "nanh"
        self._script(fake, FAKE_NANH)
        args = type("Args", (), {"directory": cell_root, "binary": fake,
                                  "harness": "codex", "model": "qwen3.6"})()
        previous = os.environ.copy()
        os.environ.update(env)
        try:
            with self.assertRaises(CELL.ProbeFailure) as failure:
                CELL.live(args, {})
        finally:
            os.environ.clear()
            os.environ.update(previous)
        self.assertEqual(failure.exception.stage, "harness-run")
        self.assertEqual(failure.exception.status, 17)

    def test_cell_live_retains_aider_output_category_from_private_marker(self):
        cell_root = self.root / "aider-cell"
        cell_root.mkdir()
        fake_key = "synthetic-provider-key"
        previous = os.environ.copy()
        os.environ.update({"NAN_API_KEY": fake_key, "NAN_CANARY_FAKE_MODE": "aidercompletionmissing",
                           "NAN_CANARY_MODEL_LOG": str(self.root / "aider-models.log")})
        fake = self.bin / "nanh"
        try:
            with self.assertRaises(CELL.ProbeFailure) as failure:
                CELL.live(type("Args", (), {"directory": cell_root, "binary": fake,
                                             "harness": "aider", "model": "qwen3.6"})(), {})
        finally:
            os.environ.clear()
            os.environ.update(previous)
        self.assertEqual(failure.exception.stage, "completion-marker")
        self.assertEqual(failure.exception.diagnostic,
                         "aider-completion-marker-stdout-empty-stderr-nonempty")

    def test_cell_live_and_report_cover_all_aider_output_categories(self):
        categories = {
            "aidercategory-stdout-empty-stderr-empty": "aider-completion-marker-stdout-empty-stderr-empty",
            "aidercategory-stdout-empty-stderr-nonempty": "aider-completion-marker-stdout-empty-stderr-nonempty",
            "aidercategory-stdout-nonempty-stderr-empty": "aider-completion-marker-stdout-nonempty-stderr-empty",
            "aidercategory-stdout-nonempty-stderr-nonempty": "aider-completion-marker-stdout-nonempty-stderr-nonempty",
        }
        for mode, diagnostic in categories.items():
            with self.subTest(mode=mode):
                directory = self.root / mode
                directory.mkdir()
                (directory / "state.json").write_text(json.dumps({
                    "startedAt": CELL.timestamp(), "durationMilliseconds": 0,
                    "checks": [{"name": "install-and-diagnose", "status": "passed"},
                               {"name": "deterministic-conformance", "status": "passed"}],
                    "outcome": "passed"}))
                previous = os.environ.copy()
                os.environ.update({"NAN_API_KEY": "synthetic-provider-key",
                                   "NAN_CANARY_FAKE_MODE": mode,
                                   "NAN_CANARY_MODEL_LOG": str(self.root / (mode + ".log"))})
                try:
                    with self.assertRaises(CELL.ProbeFailure) as failure:
                        CELL.live(type("Args", (), {"directory": directory, "binary": self.bin / "nanh",
                                                     "harness": "aider", "model": "qwen3.6"})(), {})
                finally:
                    os.environ.clear()
                    os.environ.update(previous)
                self.assertEqual(failure.exception.diagnostic, diagnostic)
                args = type("Args", (), {"directory": directory, "output": directory / "report.json",
                                          "stage": "live", "trigger": "manual", "model": "qwen3.6",
                                          "harness": "aider", "canary": self.root / "canary"})()
                with mock.patch.object(CELL, "private_command", return_value=0):
                    CELL.failed_report(args, failure.exception)
                report = json.loads(args.output.read_text())
                self.assertEqual(report["failure"]["code"], f"live-{diagnostic}-exit-1")
                self.assertNotIn("synthetic-provider-key", args.output.read_text())

    def test_failed_report_projects_probe_stage_and_exit_as_safe_code(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            directory = root / "cell"
            directory.mkdir()
            (directory / "state.json").write_text(json.dumps({
                "startedAt": CELL.timestamp(), "durationMilliseconds": 0,
                "checks": [{"name": "install-and-diagnose", "status": "passed"},
                           {"name": "deterministic-conformance", "status": "passed"}],
                "outcome": "passed",
            }))
            args = type("Args", (), {"directory": directory, "output": root / "report.json",
                                      "stage": "live", "trigger": "manual", "model": "qwen3.6",
                                      "harness": "codex", "canary": root / "canary"})()
            with mock.patch.object(CELL, "private_command", return_value=0):
                CELL.failed_report(args, CELL.ProbeFailure("harness-run", 17))
            report = json.loads(args.output.read_text())
            self.assertEqual(report["failure"]["code"], "live-harness-run-exit-17")
            self.assertIn("harness-run", report["failure"]["summary"])
            self.assertIn("exit status 17", report["failure"]["summary"])
            for diagnostic in ("live-child-launch", "live-credential-missing",
                               "live-usage-invalid", "live-usage-missing", "live-usage-unreadable",
                               "live-usage-malformed", "live-usage-schema-invalid",
                               "live-usage-not-observed", "live-usage-unsupported"):
                with mock.patch.object(CELL, "private_command", return_value=0):
                    CELL.failed_report(args, CELL.ProbeFailure("harness-run", 1, diagnostic))
                report = json.loads(args.output.read_text())
                self.assertEqual(report["failure"]["code"], diagnostic + "-exit-1")
            with mock.patch.object(CELL, "private_command", return_value=0):
                CELL.failed_report(args, CELL.ProbeFailure("harness-run", 1, "private-provider-key"))
            self.assertNotIn("private-provider-key", args.output.read_text())

    def test_failed_report_maps_closed_probe_categories_without_reflection(self):
        categories = tuple(CELL.PROBE_DIAGNOSTICS)
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            for diagnostic in categories:
                directory = root / diagnostic
                directory.mkdir()
                (directory / "state.json").write_text(json.dumps({
                    "startedAt": CELL.timestamp(), "durationMilliseconds": 0,
                    "checks": [{"name": "install-and-diagnose", "status": "passed"},
                               {"name": "deterministic-conformance", "status": "passed"}],
                    "outcome": "passed",
                }))
                args = type("Args", (), {"directory": directory, "output": directory / "report.json",
                                          "stage": "live", "trigger": "manual", "model": "qwen3.6",
                                          "harness": "aider", "canary": root / "canary"})()
                with mock.patch.object(CELL, "private_command", return_value=0):
                    stage = "completion-marker"
                    if diagnostic in CELL.MIMO_PROBE_DIAGNOSTICS:
                        args.harness, stage = "mimo-code", "tool-evidence"
                    CELL.failed_report(args, CELL.ProbeFailure(stage, 1, diagnostic))
                report = json.loads(args.output.read_text())
                self.assertEqual(report["failure"]["code"], f"live-{diagnostic}-exit-1")
                self.assertNotIn("secret", args.output.read_text())

    def test_diagnostic_code_requires_aider_completion_exit_one(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            directory = root / "cell"
            directory.mkdir()
            (directory / "state.json").write_text(json.dumps({
                "startedAt": CELL.timestamp(), "durationMilliseconds": 0,
                "checks": [{"name": "install-and-diagnose", "status": "passed"},
                           {"name": "deterministic-conformance", "status": "passed"}],
                "outcome": "passed"}))
            args = type("Args", (), {"directory": directory, "output": root / "report.json",
                                      "stage": "live", "trigger": "manual", "model": "qwen3.6",
                                      "harness": "aider", "canary": root / "canary"})()
            mismatch = CELL.ProbeFailure(
                "completion-marker", 2,
                "aider-completion-marker-stdout-empty-stderr-empty")
            with mock.patch.object(CELL, "private_command", return_value=0):
                CELL.failed_report(args, mismatch)
            self.assertEqual(json.loads(args.output.read_text())["failure"]["code"],
                             "live-completion-marker-exit-2")

    def test_cleanup_failure_overrides_probe_diagnostic(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            directory = root / "cell"
            directory.mkdir()
            (directory / "state.json").write_text(json.dumps({
                "startedAt": CELL.timestamp(), "durationMilliseconds": 0,
                "checks": [{"name": "install-and-diagnose", "status": "passed"},
                           {"name": "deterministic-conformance", "status": "passed"}],
                "outcome": "passed",
            }))
            args = type("Args", (), {"directory": directory, "output": root / "report.json",
                                      "stage": "live", "trigger": "manual", "model": "qwen3.6",
                                      "harness": "aider", "canary": root / "canary"})()
            with mock.patch.object(CELL, "private_command", return_value=0):
                CELL.failed_report(args, CELL.ProbeCleanupError("cleanup"))
            report = json.loads(args.output.read_text())
            self.assertEqual(report["failure"]["phase"], "cleanup")
            self.assertNotIn("code", report["failure"])


if __name__ == "__main__":
    unittest.main()
