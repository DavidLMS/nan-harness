#!/usr/bin/env python3
"""Static installer contracts that run without Windows or network access."""
from pathlib import Path
import unittest
import shutil
import subprocess
import tempfile

SCRIPT = (Path(__file__).resolve().parents[1] / "guest" / "install-harness.ps1").read_text(encoding="utf-8")


class WindowsInstallerTests(unittest.TestCase):
    def test_native_paths_use_exact_sources_and_private_cell_roots(self):
        for marker in (
            "Copy-PinnedHermesInstaller $hermesInstall $Ref",
            "can1357/oh-my-pi",
            "omp-windows-x64.exe",
                "https://code.kimi.com/kimi-code/install.ps1",
            "aaif-goose/goose",
            "goose-x86_64-pc-windows-msvc.zip",
        ):
            self.assertIn(marker, SCRIPT)
        self.assertIn("$bin = Join-Path $cell 'bin'", SCRIPT)
        self.assertIn("NPM_CONFIG_PREFIX", (Path(__file__).resolve().parents[1] / "actions" / "windows_diagnostic.py").read_text())

    def test_shell_seeking_harnesses_use_the_official_installers(self):
        # Kimi and OpenClaw install through the same official installers the product uses:
        # they pin the resolved version and bootstrap what the harness's shell tools need.
        self.assertIn("https://code.kimi.com/kimi-code/install.ps1", SCRIPT)
        self.assertIn("$env:KIMI_VERSION = $Version", SCRIPT)
        # Hermes stages its own launchers only when it manages the virtual environment, so
        # the cell must not skip it.
        self.assertNotIn("'-NoVenv'", SCRIPT)
        self.assertIn("@('-SkipSetup','-HermesHome',$hermesHome,'-InstallDir',$hermesInstall", SCRIPT)
        self.assertIn("'-Commit',$Ref,'-Branch',$branch,'-NonInteractive','-Json','-SkipBrowser'", SCRIPT)
        self.assertIn("'ls-remote','--heads'", SCRIPT)
        self.assertIn('$releaseBranch = "release/$Version"', SCRIPT)
        self.assertIn('[regex]::Escape("refs/heads/$releaseBranch")', SCRIPT)
        self.assertNotIn("'-ForceCommit'", SCRIPT)
        self.assertIn("'fetch','--depth','1','origin',$Ref", SCRIPT)
        self.assertIn("'checkout','--detach',$Ref", SCRIPT)
        self.assertIn("Hermes checkout is not a retryable Git repository", SCRIPT)
        self.assertIn('$privateProcessText = $errTask.Result + "`n" + $outTask.Result', SCRIPT)
        # A missing staged launcher is reported by the installer instead of surfacing later as
        # an uninstalled harness in the product's doctor.
        self.assertIn("'launcher-missing'", SCRIPT)
        self.assertIn("https://openclaw.ai/install.ps1", SCRIPT)
        self.assertNotIn("'openclaw' { Npm", SCRIPT)

    def test_vibe_stages_its_app_server_launcher_beside_the_cli_launcher(self):
        # Vibe's CLI resolves vibe-app-server.exe next to the launcher it was started from.
        # A copied vibe.exe alone passes --version but fails every headless run with exit 2.
        block = SCRIPT.split("'mistral-vibe' {", 1)[1].split("'aider' {", 1)[0]
        self.assertIn("@('vibe.exe','vibe-app-server.exe')", block)
        self.assertIn('(Join-Path $venv "Scripts/$launcher") (Join-Path $bin $launcher)', block)

    @unittest.skipUnless(shutil.which('pwsh'), 'PowerShell runtime is unavailable')
    def test_pinned_installer_uses_blob_bytes_despite_checkout_filters(self):
        function = SCRIPT.split('function Copy-PinnedHermesInstaller', 1)[1].split('function Invoke-HermesPinned', 1)[0]
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            repository = root / 'repository'
            repository.mkdir()
            def git(*args):
                return subprocess.run(['git', '-C', str(repository), *args], check=True,
                                      capture_output=True, text=True).stdout.strip()
            git('init')
            source = repository / 'scripts/install.ps1'
            source.parent.mkdir()
            original = b"Write-Output 'official fixture'\n"
            source.write_bytes(original)
            (repository / '.gitattributes').write_text('*.ps1 text eol=crlf\n')
            git('add', '.')
            git('-c', 'user.name=Fixture', '-c', 'user.email=fixture@example.invalid',
                'commit', '-m', 'Fixture')
            revision = git('rev-parse', 'HEAD')
            script = root / 'test.ps1'
            script.write_text("""param($Repository, $Revision, $tmp)
$ErrorActionPreference = 'Stop'
$stdoutLog = Join-Path $tmp 'stdout.log'
function Set-InstallDiagnostic { }
function Invoke-Native($File, $Arguments, $Executable, $Subphase) {
  $output = & git @Arguments
  if ($LASTEXITCODE -ne 0) { throw 'git failed' }
  [IO.File]::WriteAllText($stdoutLog, ($output -join "`n"))
}
function Copy-PinnedHermesInstaller""" + function + """
try { $null = Copy-PinnedHermesInstaller $Repository $Revision }
catch { exit 7 }
""")
            def run():
                return subprocess.run(['pwsh', '-NoProfile', '-File', str(script),
                    str(repository), revision, str(root)], capture_output=True).returncode
            self.assertEqual(run(), 0)
            self.assertEqual((root / 'official-installer.ps1').read_bytes(), original)
            source.write_bytes(b"Write-Output 'changed'\n")
            self.assertEqual(run(), 0)
            self.assertEqual((root / 'official-installer.ps1').read_bytes(), original)
            source.unlink()
            self.assertEqual(run(), 0)
            self.assertEqual((root / 'official-installer.ps1').read_bytes(), original)
            revision = '0' * 40
            self.assertEqual(run(), 7)

    def test_safe_argument_boundary_does_not_use_start_process_argumentlist(self):
        self.assertIn("ProcessStartInfo", SCRIPT)
        self.assertIn("ArgumentList.Add", SCRIPT)
        self.assertNotIn("Start-Process", SCRIPT)
        collector = (Path(__file__).resolve().parents[1] / "actions" / "windows_diagnostic.py").read_text()
        self.assertIn('"pwsh"', collector)
        self.assertNotIn('"powershell"', collector)
        self.assertIn("WindowsJob", collector)
        self.assertNotIn('"taskkill"', collector)
        self.assertIn("'npm-node'", SCRIPT)
        self.assertIn("Get-Command node.exe", SCRIPT)
        self.assertIn("node_modules/npm/bin/npm-cli.js", SCRIPT)
        self.assertNotIn("$env:ComSpec", SCRIPT)
        self.assertIn("npm(?: ERR!| error) code", SCRIPT)
        self.assertIn("npm-command-missing", SCRIPT)
        self.assertNotIn("@('/d','/c',$command)", SCRIPT)
        # A nested installer's own failure class is recorded, so hermes does not report only
        # the generic installer-failed reason.
        self.assertIn("processCategory", SCRIPT)
        self.assertIn("installer-refused", SCRIPT)
        self.assertIn("pipCategory", SCRIPT)
        self.assertIn("PythonVersion", SCRIPT)
        self.assertIn('"-$PythonVersion"', SCRIPT)

    def test_exact_version_and_structured_prime_fx_probe_reasons(self):
        self.assertIn("$Version", SCRIPT)
        self.assertIn("Probe-OfficialWindowsMetadata", SCRIPT)
        self.assertIn("official platform metadata is inconclusive", SCRIPT)
        self.assertIn("official platform metadata probe failed", SCRIPT)
        self.assertIn("$Version -notmatch", SCRIPT)
        self.assertIn("official-metadata-no-windows-asset", SCRIPT)

    def test_closed_diagnostic_marker_has_bounded_fields(self):
        self.assertIn("schemaVersion = 2", SCRIPT)
        for marker in ("subphase", "executable", "exitCode", "win32Error", "httpStatus", "assetReason", "npmCode", "pipCategory"):
            self.assertIn(marker, SCRIPT)

    def test_official_web_requests_retry_only_transient_failures(self):
        self.assertIn("$script:WebRetryDelays = @(5, 15, 30)", SCRIPT)
        self.assertIn("if ($status -in @(408, 429, 500, 502, 503, 504)) { return $true }", SCRIPT)
        self.assertIn("'X-RateLimit-Remaining'", SCRIPT)
        self.assertIn("[Math]::Min($seconds, 60)", SCRIPT)
        for request in ("Invoke-WebWithRetry { Invoke-WebRequest -Uri $Uri -UseBasicParsing -TimeoutSec 180 -OutFile $Destination }",
                        "Invoke-WebWithRetry { Invoke-RestMethod -Uri $api -Headers $headers -TimeoutSec 30 }"):
            self.assertIn(request, SCRIPT)
        bare = [line for line in SCRIPT.splitlines()
                if ("Invoke-WebRequest" in line or "Invoke-RestMethod" in line) and "Invoke-WebWithRetry" not in line]
        self.assertEqual(bare, [])
        self.assertIn("'EBUSY' { 'file-busy' }", SCRIPT)

    def test_private_logs_are_removed_on_success_and_failure(self):
        self.assertIn("finally", SCRIPT)
        self.assertIn("Remove-Item -LiteralPath $stdoutLog,$stderrLog", SCRIPT)
        self.assertNotIn("NAN_API_KEY", SCRIPT)
        self.assertNotIn("GITHUB_TOKEN", SCRIPT)


if __name__ == "__main__":
    unittest.main()
