#!/usr/bin/env python3
"""Run full deterministic qualification only inside a disposable hosted session."""
import argparse
from contextlib import nullcontext
import hashlib
import json
import struct
import os
from pathlib import Path
import re
import subprocess
import sys
import time

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(Path(__file__).resolve().parent))
sys.path.insert(0, str(ROOT / 'canary/actions'))
from cell import private_command, ensure_private_directory, write_json
from desktop_diagnostics import Capture
from zed_retry_trace import Capture as ZedRetryTrace
from windows_foreground_session import prepare as prepare_windows_foreground
from codex_release import CODEX_PROJECT_RELEASES, CODEX_PROJECT_VERSIONS
from desktop_qualification import (APPS, FOREGROUND_FAILURE_STAGES, PREPARATION_FAILURES, RUNNER_PHASES, bounded_json, cell,
                                   digest, envelope, reduce_report)
from desktop_suite import read_frozen_manifest

# Start from a session allowlist, rather than attempting to enumerate every
# provider, cloud, Actions or user credential an inherited environment can hold.
SESSION_ENV = {'PATH', 'HOME', 'TMPDIR', 'TMP', 'TEMP', 'USER', 'LOGNAME', 'SHELL',
               'USERPROFILE', 'APPDATA', 'LOCALAPPDATA', 'SystemRoot', 'SYSTEMROOT', 'COMSPEC', 'PATHEXT',
               'LANG', 'LC_ALL', 'DISPLAY', 'XAUTHORITY', 'DBUS_SESSION_BUS_ADDRESS',
               'XDG_RUNTIME_DIR', 'XDG_STATE_HOME', 'GITHUB_ACTIONS', 'RUNNER_ENVIRONMENT', 'RUNNER_OS'}
ZED_HELPERS = {'FEASIBILITY_ZED_INPUT_DRIVER', 'FEASIBILITY_ZED_INPUT_DRIVER_MODE',
               'FEASIBILITY_ZED_EXPORT_PARSER', 'FEASIBILITY_ZED_ZSTD',
               'FEASIBILITY_ZED_RESPONSE_METHOD', 'NANH_ZED_ICON_TEMPLATES', 'FEASIBILITY_ZED_INPUT_SCRIPT'}
WINDOWS_PROOF = {'FEASIBILITY_WINDOWS_PROOF_PYTHON', 'FEASIBILITY_WINDOWS_PROOF_SCRIPT'}
HERMES_RUNTIME = {'HERMES_DESKTOP_HERMES_ROOT', 'HERMES_DESKTOP_HERMES'}
HERMES_RETRY_SUBTREE_SOURCE = '0.17.6:f97608f178d1ffeca59860195ab7da295f7c8e5f'
CLAUDE_WINDOWS_BOOTSTRAP_SHA256 = '97910a0668710a80315da1ab12d215c4b8d58d9f159886493e37848feb92351e'
CLAUDE_BOOTSTRAP_SHA256 = '83126565df48e98691a3845f27bb7ee78d0632aa14b5881adad8c7ac4f0a3adf'
# Qualification only drives the checker's scripted local provider. NaN calls are
# disabled in this mode, so a replayed prompt can never reach a real provider.
CHECKER_MODE = 'deterministic'
RUN_ID = re.compile(r'[0-9a-f]{32}\Z')


class PreparedAppUnavailable(ValueError):
    def __init__(self, reason):
        super().__init__('prepared app is unavailable')
        self.reason = reason if type(reason) is str and reason in PREPARATION_FAILURES else 'unclassified'


def require_prepared_app(apps, app):
    if (type(apps) is not list or len(apps) != 1 or type(apps[0]) is not dict
            or apps[0].get('app') != app):
        raise PreparedAppUnavailable('receipt-shape')
    if apps[0].get('blocked') is not None:
        raise PreparedAppUnavailable(apps[0]['blocked'])


def validate_claude_bundle(executable):
    # Prepared/frozen receipts bind bytes; this additionally rejects arbitrary
    # adopted binaries and ensures the direct official bundle entry point.
    if (executable.is_symlink() or not executable.is_file()
            or executable.name != 'Claude' or executable.parent.name != 'MacOS'
            or executable.parent.parent.name != 'Contents'
            or executable.parent.parent.parent.name != 'Claude.app'
            or executable.resolve() != executable):
        raise ValueError('Claude native bundle is invalid')
    contents = executable.parent.parent
    for relative in ('Info.plist', 'Resources/app.asar'):
        document = contents / relative
        if document.is_symlink() or not document.is_file() or document.resolve() != document:
            raise ValueError('Claude native bundle is invalid')

    asar = contents / 'Resources/app.asar'
    with asar.open('rb') as archive:
        prefix = archive.read(16)
        if len(prefix) != 16:
            raise ValueError('Claude bootstrap is invalid')
        size_payload, header_size, header_payload, json_size = struct.unpack('<4I', prefix)
        if (size_payload != 4 or not 0 < json_size <= 16 * 1024 * 1024
                or header_payload != header_size - 4
                or header_size != 8 + (json_size + 3) // 4 * 4):
            raise ValueError('Claude bootstrap is invalid')
        header = json.loads(archive.read(json_size))
        entry = header['files']['.vite']['files']['build']['files']['index.pre.js']
        size, offset = entry.get('size'), entry.get('offset')
        if (type(size) is not int or not 0 < size <= 16 * 1024 * 1024
                or type(offset) is not str or not offset.isascii() or not offset.isdecimal()
                or len(offset) > 20 or entry.get('unpacked') is True or 'link' in entry):
            raise ValueError('Claude bootstrap is invalid')
        archive.seek(8 + header_size + int(offset))
        bootstrap = archive.read(size)
        if len(bootstrap) != size or hashlib.sha256(bootstrap).hexdigest() != CLAUDE_BOOTSTRAP_SHA256:
            raise ValueError('Claude bootstrap differs from the inspected release')



def validate_codex_project_release(release, executable_hash, platform='windows'):
    # Native flags and renderer controls were inspected in each platform's bytes.
    pinned = CODEX_PROJECT_RELEASES.get(platform)
    if (pinned is None or release.get('version') != CODEX_PROJECT_VERSIONS.get(platform)
            or release.get('digest') != 'sha256:' + pinned[0]
            or executable_hash != pinned[1]):
        raise ValueError('Codex project trial requires the inspected official release')


def validate_claude_windows_bundle(executable):
    # The pinned MSIX stores app/claude.exe; Windows names are case-insensitive.
    # Canonical identity and bootstrap bytes remain independent requirements.
    if (not executable.is_absolute() or executable.name.casefold() != 'claude.exe' or executable.parent.name.casefold() != 'app'
            or executable.is_symlink() or not executable.is_file() or executable.resolve() != executable):
        raise ValueError('claude-windows-executable-invalid')
    asar = executable.parent / 'resources/app.asar'
    if asar.is_symlink() or not asar.is_file() or asar.resolve() != asar:
        raise ValueError('claude-windows-bootstrap-invalid')
    try:
        with asar.open('rb') as archive:
            header = archive.read(16)
            if len(header) != 16:
                raise ValueError('claude-windows-bootstrap-invalid')
            _, header_size, _, json_size = struct.unpack('<4I', header)
            if not 0 < json_size <= 1024 * 1024 or header_size < json_size:
                raise ValueError('claude-windows-bootstrap-invalid')
            metadata = json.loads(archive.read(json_size))
            entry = metadata['files']['.vite']['files']['build']['files']['index.pre.js']
            size, offset = entry['size'], int(entry['offset'])
            if type(size) is not int or not 0 < size <= 2 * 1024 * 1024 or offset < 0:
                raise ValueError('claude-windows-bootstrap-invalid')
            archive.seek(8 + header_size + offset)
            data = archive.read(size)
            if len(data) != size or hashlib.sha256(data).hexdigest() != CLAUDE_WINDOWS_BOOTSTRAP_SHA256:
                raise ValueError('claude-windows-bootstrap-mismatch')
    except (KeyError, TypeError, json.JSONDecodeError, struct.error, OverflowError):
        raise ValueError('claude-windows-bootstrap-invalid') from None


def validate_zed_panel_release(release, executable_hash):
    if (release.get('version') != '1.22.0'
            or release.get('digest') != 'sha256:5ce3991b34a8fad0a23625f5821cda601c7150a6cc69683c097b8d1b083abc50'
            or executable_hash != '443670f58a31e7410d0cec0577dd4ebbea6af27e53252c4e6f43d1715d798ba4'):
        raise ValueError('Zed panel layout source differs')


def hermes_retry_subtree_policy(app, platform, release):
    expected = dict(version='0.17.6', revision='f97608f178d1ffeca59860195ab7da295f7c8e5f',
        channel='github-source:NousResearch/hermes-agent', format='source',
        url='https://github.com/NousResearch/hermes-agent.git')
    if (app == 'hermes-desktop' and platform == 'windows'
            and all(release.get(key) == value for key, value in expected.items())):
        return HERMES_RETRY_SUBTREE_SOURCE
    return None


def qualification_environment(app, facts, real_nanh, executable, inherited=None):
    source = os.environ if inherited is None else inherited
    if source.get('GITHUB_ACTIONS') != 'true' or source.get('RUNNER_ENVIRONMENT') != 'github-hosted':
        raise ValueError('disposable hosted session required')
    if source.get('NANH_ZED_CURSOR_HIT') is not None and app != 'zed-desktop':
        raise ValueError('Zed cursor hit trial is unavailable')
    enter_policy = source.get('NANH_ZED_ENTER_POLICY')
    if enter_policy is not None and (app != 'zed-desktop' or source.get('RUNNER_OS') != 'Linux'
            or enter_policy != 'owned-decoration-crossing' or source.get('NANH_ZED_CURSOR_HIT') != '1'
            or source.get('NANH_ZED_XRECORD') != '1'):
        raise ValueError('Zed owned cursor entry trial is unavailable')
    xi2 = source.get('NANH_ZED_XI2_PAYLOAD')
    if xi2 is not None and (app != 'zed-desktop' or source.get('RUNNER_OS') != 'Linux'
            or xi2 != '1' or source.get('NANH_ZED_CURSOR_HIT') != '1'
            or source.get('NANH_ZED_XRECORD') != '1'):
        raise ValueError('Zed passive XI2 payload diagnostic is unavailable')
    hit_policy=source.get('NANH_ZED_RETRY_HIT_POLICY')
    if hit_policy is not None and (app!='zed-desktop' or source.get('RUNNER_OS')!='Linux'
            or source.get('NANH_ZED_CURSOR_HIT')!='1' or hit_policy!='accessibility'):
        raise ValueError('Zed accessible target policy is unavailable')
    cursor_theme = source.get('NANH_ZED_CURSOR_THEME')
    if cursor_theme is not None and (app != 'zed-desktop' or source.get('RUNNER_OS') != 'Linux'
            or cursor_theme != 'adwaita-24' or source.get('NANH_ZED_CURSOR_HIT') != '1'):
        raise ValueError('Zed fixed cursor theme trial is unavailable')
    if source.get('NANH_CLAUDE_MAC_NATIVE_CHAT') is not None and app != 'claude-desktop':
        raise ValueError('Claude native Chat controller is unavailable')
    if source.get('NANH_CLAUDE_MAC_CHAT_NAVIGATION') is not None and app != 'claude-desktop':
        raise ValueError('Claude native Chat navigation is unavailable')
    if source.get('NANH_CLAUDE_PERSIST_OWNERS') is not None and app != 'claude-desktop':
        raise ValueError('Claude persist owner diagnostic is unavailable')
    if source.get('NANH_CLAUDE_WINDOWS_CHAT_ONLY') is not None and app != 'claude-desktop':
        raise ValueError('Claude Windows Chat-only trial is unavailable')
    persist_policy = source.get('NANH_CLAUDE_WINDOWS_PERSIST_POLICY')
    if persist_policy is not None and (app != 'claude-desktop' or source.get('RUNNER_OS') != 'Windows'
            or persist_policy != 'std-rename' or source.get('NANH_CLAUDE_WINDOWS_FRESH_PROFILE') != '1'
            or source.get('NANH_CLAUDE_WINDOWS_CHAT_ONLY') != '1'):
        raise ValueError('Claude Windows persistence trial is unavailable')
    for key in ('NANH_CLAUDE_WINDOWS_FRESH_PROFILE', 'NANH_CLAUDE_WINDOWS_NATIVE_CHAT'):
        if source.get(key) is not None and app != 'claude-desktop':
            raise ValueError('Claude Windows native trial is unavailable')
    if source.get('NANH_CLAUDE_WINDOWS_SOURCE_POLICY') is not None:
        raise ValueError('Claude Windows source policy must be derived')
    if source.get('FEASIBILITY_HERMES_RETRY_SUBTREE_SOURCE') is not None:
        raise ValueError('Hermes retry subtree source policy must be derived')
    layout = source.get('NANH_ZED_LAYOUT_POLICY')
    if layout is not None and (app != 'zed-desktop' or source.get('RUNNER_OS') != 'Linux' or layout != 'zoom-before-send'):
        raise ValueError('Zed layout trial is unavailable')
    retry_method = source.get('NANH_ZED_RETRY_METHOD')
    if retry_method is not None and (app != 'zed-desktop' or source.get('RUNNER_OS') != 'Linux' or retry_method != 'atspi-click'):
        raise ValueError('Zed native Retry trial is unavailable')
    zoom = source.get('NANH_ZED_PANEL_ZOOM')
    if zoom is not None and (app != 'zed-desktop' or source.get('RUNNER_OS') != 'Linux' or zoom != 'observe'):
        raise ValueError('Zed panel zoom diagnostic is unavailable')
    if source.get('NANH_CODEX_OWNED_MOVE') is not None and (
            source.get('NANH_CODEX_OWNED_MOVE') != 'source-point' or app != 'chatgpt-desktop'
            or source.get('RUNNER_OS') != 'macOS'
            or source.get('NANH_CODEX_PROJECT_POLICY') != 'open-project'
            or source.get('NANH_CODEX_PUBLIC_ONBOARDING') != 'engineering'):
        raise ValueError('Codex owned move source policy is unavailable')
    if source.get('NANH_CODEX_PROJECT_POLICY') is not None and app != 'chatgpt-desktop':
        raise ValueError('Codex native project policy is unavailable')
    if source.get('NANH_CLAUDE_LINUX_NATIVE_CHAT') is not None and (app != 'claude-desktop' or source.get('RUNNER_OS') != 'Linux' or source.get('NANH_CLAUDE_LINUX_NATIVE_CHAT') != 'first-turn'):
        raise ValueError('Claude Linux native Chat trial is unavailable')
    if source.get('NANH_CLAUDE_LINUX_CHAT_ONLY') is not None and (app != 'claude-desktop' or source.get('RUNNER_OS') != 'Linux' or (source.get('NANH_DESKTOP_QUALIFICATION_MODE') != 'startup-baseline' and source.get('NANH_CLAUDE_LINUX_NATIVE_CHAT') != 'first-turn') or source.get('NANH_CLAUDE_LINUX_CHAT_ONLY') != '1'):
        raise ValueError('Claude Linux Chat-only trial is unavailable')
    if source.get('NANH_CLAUDE_WINDOWS_MCP_URL') is not None:
        raise ValueError('Claude Windows read fixture URL must be derived')
    windows_mcp = source.get('NANH_CLAUDE_WINDOWS_MCP_FIXTURE')
    if windows_mcp is not None and (
            windows_mcp != 'read-only' or app != 'claude-desktop'
            or source.get('RUNNER_OS') != 'Windows'
            or source.get('NANH_CLAUDE_WINDOWS_FRESH_PROFILE') != '1'
            or source.get('NANH_CLAUDE_WINDOWS_NATIVE_CHAT') != '1'
            or source.get('NANH_CLAUDE_WINDOWS_CHAT_ONLY') != '1'
            or source.get('NANH_CLAUDE_WINDOWS_PROFILE_POLICY') != 'private-env'
            or source.get('NANH_CLAUDE_MCP_FIXTURE') is not None
            or source.get('NANH_CLAUDE_LINUX_MCP_FIXTURE') is not None):
        raise ValueError('Claude Windows read fixture policy is unavailable')
    linux_mcp = source.get('NANH_CLAUDE_LINUX_MCP_FIXTURE')
    if linux_mcp is not None and (linux_mcp != 'read-only' or app != 'claude-desktop'
            or source.get('RUNNER_OS') != 'Linux'
            or (source.get('NANH_DESKTOP_QUALIFICATION_MODE') != 'startup-baseline'
                and source.get('NANH_CLAUDE_LINUX_NATIVE_CHAT') != 'first-turn')
            or source.get('NANH_CLAUDE_LINUX_CHAT_ONLY') != '1'
            or source.get('NANH_CLAUDE_MCP_FIXTURE') is not None):
        raise ValueError('Claude Linux read fixture policy is unavailable')
    panel_layout = source.get('NANH_ZED_PANEL_LAYOUT')
    if panel_layout is not None and (panel_layout not in {'fixed-wide', 'fixed-wide-compact'} or app != 'zed-desktop'
            or source.get('RUNNER_OS') != 'Linux'
            or source.get('NANH_ZED_LAYOUT_POLICY') is not None or source.get('NANH_ZED_PANEL_ZOOM') is not None):
        raise ValueError('Zed panel layout trial is unavailable')
    screen_policy = source.get('NANH_ZED_SCREEN_POLICY')
    if screen_policy is not None and (screen_policy != 'height-1536' or app != 'zed-desktop'
            or source.get('RUNNER_OS') != 'Linux' or panel_layout != 'fixed-wide'
            or source.get('FEASIBILITY_ZED_MAXIMIZED') != '1'):
        raise ValueError('Zed screen trial is unavailable')
    environment = {key: value for key, value in source.items() if key in SESSION_ENV}
    if source.get('RUNNER_OS') == 'Windows':
        for key in WINDOWS_PROOF:
            value = source.get(key)
            if not value:
                raise ValueError('Windows ownership helper is missing')
            path = Path(value)
            if not path.is_absolute() or not path.is_file() or path.is_symlink():
                raise ValueError('Windows ownership helper is invalid')
            environment[key] = value
    environment.update(NANH_DESKTOP_QUALIFICATION_FACTS=str(facts),
                       FEASIBILITY_FACTS=str(facts), FEASIBILITY_REAL_NANH=str(real_nanh))
    if app == 'zed-desktop':
        environment.update({key: value for key, value in source.items() if key in ZED_HELPERS})
        # The Xvfb wrapper explicitly opts into software rendering. Dropping
        # this flag makes Zed show a full-window Unsupported GPU prompt, whose
        # backdrop intercepts pointer input even when Retry remains accessible.
        if source.get('RUNNER_OS') == 'Linux' and source.get('ZED_ALLOW_EMULATED_GPU') == '1':
            environment['ZED_ALLOW_EMULATED_GPU'] = '1'
        if layout is not None:
            environment['NANH_ZED_LAYOUT_POLICY'] = layout
        if zoom is not None:
            environment['NANH_ZED_PANEL_ZOOM'] = zoom
        if retry_method is not None:
            environment['NANH_ZED_RETRY_METHOD'] = retry_method
        cursor = source.get('NANH_ZED_CURSOR_HIT')
        if cursor is not None:
            if cursor != '1' or source.get('RUNNER_OS') != 'Linux':
                raise ValueError('Zed cursor hit trial is unavailable')
            environment['NANH_ZED_CURSOR_HIT'] = cursor
            if hit_policy is not None:
                environment['NANH_ZED_RETRY_HIT_POLICY']=hit_policy
        if cursor_theme is not None:
            # Frozen x11rb 0.13.2 loads theme and size once before cursor caching.
            # Use an installed public theme in the disposable hosted trial only.
            environment['XCURSOR_THEME'] = 'Adwaita'
            environment['XCURSOR_SIZE'] = '24'

        delivery = source.get('NANH_ZED_XRECORD')
        if delivery is not None:
            if delivery != '1' or source.get('RUNNER_OS') != 'Linux':
                raise ValueError('Zed delivery diagnostic is unavailable')
            environment['NANH_ZED_XRECORD'] = delivery
        if xi2 is not None:
            environment['NANH_ZED_XI2_PAYLOAD'] = xi2
        if enter_policy is not None:
            environment['NANH_ZED_ENTER_POLICY'] = enter_policy
        if (environment.get('FEASIBILITY_ZED_INPUT_DRIVER_MODE') != 'paste'
                or environment.get('FEASIBILITY_ZED_RESPONSE_METHOD') != 'thread-export'
                or not all(environment.get(key) for key in ZED_HELPERS - {'NANH_ZED_ICON_TEMPLATES', 'FEASIBILITY_ZED_INPUT_SCRIPT'})):
            raise ValueError('qualification requires native input and thread export helpers')
    elif app == 'hermes-desktop':
        environment.update({key: value for key, value in source.items() if key in HERMES_RUNTIME})
        policy = source.get('FEASIBILITY_HERMES_NAMESPACE_POLICY', 'default')
        if policy not in {'default', 'scoped-apparmor-userns'}:
            raise ValueError('namespace policy is invalid')
        readiness = source.get('FEASIBILITY_HERMES_READINESS_POLICY')
        if readiness is not None:
            if readiness != 'current-catalog' or source.get('RUNNER_OS') != 'Windows':
                raise ValueError('Hermes readiness policy is unavailable')
            # nANH writes active-profile.json with the owned nan profile and
            # Electron pins that profile before spawning its local backend.
            environment.update(FEASIBILITY_HERMES_READINESS_POLICY=readiness,
                               FEASIBILITY_HERMES_CATALOG_PROFILE='nan')
        environment.update(FEASIBILITY_HERMES_NAMESPACE_POLICY=policy,
                           FEASIBILITY_HERMES_CDP='enabled', FEASIBILITY_HERMES_DOM_INPUT='1',
                           FEASIBILITY_HERMES_EXECUTABLE=str(executable),
                           FEASIBILITY_HERMES_DOM_DRIVER=str(Path(__file__).with_name('observe-hermes.cjs').resolve()))
    elif app in {'chatgpt-desktop', 'claude-desktop', 'pen-desktop'}:
        mode = source.get('NANH_DESKTOP_QUALIFICATION_MODE', 'renderer')
        if mode not in {'renderer', 'startup-baseline'}:
            raise ValueError('renderer mode is invalid')
        if source.get('NANH_CLAUDE_LINUX_NATIVE_CHAT') == 'first-turn':
            mode = 'startup-baseline'
            environment['NANH_CLAUDE_LINUX_NATIVE_CHAT'] = 'first-turn'
        native_chat = source.get('NANH_CLAUDE_MAC_NATIVE_CHAT')
        if native_chat is not None:
            if (native_chat != '1' or app != 'claude-desktop' or source.get('RUNNER_OS') != 'macOS'
                    or source.get('NANH_CLAUDE_MAC_PROFILE_POLICY') != 'native-known-folders'):
                raise ValueError('Claude native Chat controller is unavailable')
            # Full native Chat uses the same isolated known-folder acquisition,
            # without admitting Claude's packaged renderer to CDP.
            mode = 'startup-baseline'
            environment['NANH_CLAUDE_MAC_NATIVE_CHAT'] = native_chat

        windows_native = source.get('NANH_CLAUDE_WINDOWS_NATIVE_CHAT')
        windows_fresh = source.get('NANH_CLAUDE_WINDOWS_FRESH_PROFILE')
        if windows_native is not None or windows_fresh is not None:
            if (windows_native != '1' or windows_fresh != '1' or app != 'claude-desktop'
                    or source.get('RUNNER_OS') != 'Windows'
                    or source.get('NANH_CLAUDE_WINDOWS_PROFILE_POLICY') != 'private-env'
                    or source.get('NANH_CLAUDE_WINDOWS_CHAT_ONLY') != '1'):
                raise ValueError('Claude Windows native trial is unavailable')
            mode = 'startup-baseline'
            environment.update(NANH_CLAUDE_WINDOWS_NATIVE_CHAT='1',
                               NANH_CLAUDE_WINDOWS_FRESH_PROFILE='1')

        if windows_mcp is not None:
            if mode != 'startup-baseline':
                raise ValueError('Claude Windows read fixture policy is unavailable')
            environment['NANH_CLAUDE_WINDOWS_MCP_FIXTURE'] = windows_mcp

        onboarding = source.get('NANH_CODEX_PUBLIC_ONBOARDING')
        if onboarding is not None:
            if (onboarding != 'engineering' or app != 'chatgpt-desktop'
                    or source.get('RUNNER_OS') not in {'Windows', 'Linux', 'macOS'} or mode != 'renderer'):
                raise ValueError('public onboarding diagnostic is unavailable')
            environment['NANH_CODEX_PUBLIC_ONBOARDING'] = onboarding
        input_channel = source.get('NANH_CODEX_INPUT_CHANNEL')
        if input_channel is not None:
            if (input_channel != 'cdp-dom' or app != 'chatgpt-desktop'
                    or source.get('RUNNER_OS') not in {'Windows', 'Linux', 'macOS'}
                    or mode != 'renderer' or onboarding != 'engineering'):
                raise ValueError('Codex DOM input channel is unavailable')
            environment['NANH_CODEX_INPUT_CHANNEL'] = input_channel
        project_policy = source.get('NANH_CODEX_PROJECT_POLICY')
        if project_policy is not None:
            if (project_policy != 'open-project' or app != 'chatgpt-desktop'
                    or source.get('RUNNER_OS') not in {'Windows', 'Linux', 'macOS'} or mode != 'renderer'
                    or onboarding != 'engineering'):
                raise ValueError('Codex native project policy is unavailable')
            environment['NANH_CODEX_PROJECT_POLICY'] = project_policy
        owned_move = source.get('NANH_CODEX_OWNED_MOVE')
        if owned_move is not None:
            if (owned_move != 'source-point' or app != 'chatgpt-desktop'
                    or source.get('RUNNER_OS') != 'macOS' or mode != 'renderer'
                    or project_policy != 'open-project' or onboarding != 'engineering'):
                raise ValueError('Codex owned move source policy is unavailable')
            # Existing open-project gate below validates frozen release/executable
            # and derives artifact identity; caller-supplied identity is not copied.
            environment['NANH_CODEX_OWNED_MOVE'] = owned_move
        profile_policy = source.get('NANH_CLAUDE_MAC_PROFILE_POLICY')
        if profile_policy is not None:
            if (profile_policy not in {'electron-user-data-dir', 'native-known-folders'} or app != 'claude-desktop'
                    or source.get('RUNNER_OS') != 'macOS' or mode != 'startup-baseline'):
                raise ValueError('Claude native profile policy is unavailable')
            validate_claude_bundle(Path(executable))
            environment['NANH_CLAUDE_MAC_PROFILE_POLICY'] = profile_policy
        navigation = source.get('NANH_CLAUDE_MAC_CHAT_NAVIGATION')
        if navigation is not None:
            if (navigation != '1' or app != 'claude-desktop'
                    or source.get('RUNNER_OS') != 'macOS' or mode != 'startup-baseline'
                    or profile_policy != 'native-known-folders'):
                raise ValueError('Claude native Chat navigation is unavailable')
            environment['NANH_CLAUDE_MAC_CHAT_NAVIGATION'] = navigation
        mcp_fixture = source.get('NANH_CLAUDE_MCP_FIXTURE')
        if mcp_fixture is not None:
            if (mcp_fixture != 'read-only' or app != 'claude-desktop'
                    or source.get('RUNNER_OS') != 'macOS' or mode != 'startup-baseline'
                    or profile_policy != 'native-known-folders' or navigation != '1'):
                raise ValueError('Claude read fixture policy is unavailable')
            script = Path(__file__).with_name('claude-read-fixture.py').resolve(strict=True)
            source_hash = 'ecb56f97d549f3040908f1bb8f0bb32235f9b48d9572ea348098135fe7999fc0'
            if digest(script) != source_hash:
                raise ValueError('Claude read fixture source differs')
            environment.update(NANH_CLAUDE_MCP_FIXTURE=mcp_fixture,
                               NANH_CLAUDE_MCP_PYTHON=str(Path(sys.executable).resolve(strict=True)),
                               NANH_CLAUDE_MCP_SCRIPT=str(script),
                               NANH_CLAUDE_MCP_SOURCE_SHA256=source_hash)
        if linux_mcp is not None:
            script = Path(__file__).with_name('claude-read-fixture.py').resolve(strict=True)
            source_hash = 'ecb56f97d549f3040908f1bb8f0bb32235f9b48d9572ea348098135fe7999fc0'
            if digest(script) != source_hash:
                raise ValueError('Claude Linux read fixture source differs')
            environment.update(NANH_CLAUDE_LINUX_MCP_FIXTURE=linux_mcp,
                               NANH_CLAUDE_MCP_PYTHON=str(Path(sys.executable).resolve(strict=True)),
                               NANH_CLAUDE_MCP_SCRIPT=str(script),
                               NANH_CLAUDE_MCP_SOURCE_SHA256=source_hash)
        windows_profile = source.get('NANH_CLAUDE_WINDOWS_PROFILE_POLICY')
        if windows_profile is not None:
            if (windows_profile != 'private-env' or app != 'claude-desktop'
                    or source.get('RUNNER_OS') != 'Windows' or mode != 'startup-baseline'):
                raise ValueError('claude-windows-policy-invalid')
            validate_claude_windows_bundle(Path(executable))
            environment['NANH_CLAUDE_WINDOWS_PROFILE_POLICY'] = windows_profile
        windows_chat = source.get('NANH_CLAUDE_WINDOWS_CHAT_ONLY')
        if windows_chat is not None:
            if (windows_chat != '1' or app != 'claude-desktop' or source.get('RUNNER_OS') != 'Windows'
                    or mode != 'startup-baseline' or windows_profile != 'private-env'):
                raise ValueError('Claude Windows Chat-only trial is unavailable')
            environment['NANH_CLAUDE_WINDOWS_CHAT_ONLY'] = windows_chat
            if persist_policy is not None:
                environment['NANH_CLAUDE_WINDOWS_PERSIST_POLICY'] = persist_policy
        persist_owners = source.get('NANH_CLAUDE_PERSIST_OWNERS')
        if persist_owners is not None:
            if (persist_owners != '1' or app != 'claude-desktop' or source.get('RUNNER_OS') != 'Windows'
                    or mode != 'startup-baseline' or windows_profile != 'private-env'
                    or source.get('NANH_CLAUDE_PRELAUNCH_DIAGNOSTICS') != '1'):
                raise ValueError('Claude persist owner diagnostic is unavailable')
            helper = Path(__file__).with_name('claude-persist-owners.py').resolve(strict=True)
            python = Path(sys.executable).resolve(strict=True)
            if digest(helper) != 'c36a40af9911c12933acca7124424a1169f6f7d139bcd4bbb862a2c3c57e2703':
                raise ValueError('Claude persist owner source differs')
            environment.update(NANH_CLAUDE_PERSIST_OWNERS='1',NANH_CLAUDE_PERSIST_SCRIPT=str(helper),
                               NANH_CLAUDE_PERSIST_PYTHON=str(python),NANH_CLAUDE_PERSIST_PYTHON_SHA256=digest(python))
        prelaunch = source.get('NANH_CLAUDE_PRELAUNCH_DIAGNOSTICS')
        if prelaunch is not None:
            if (prelaunch != '1' or app != 'claude-desktop' or source.get('RUNNER_OS') != 'Windows'
                    or mode != 'startup-baseline' or windows_profile != 'private-env'):
                raise ValueError('Claude prelaunch diagnostics are unavailable')
            environment['NANH_CLAUDE_PRELAUNCH_DIAGNOSTICS'] = prelaunch
        if app == 'chatgpt-desktop':
            environment['FEASIBILITY_CODEX_DOM_DRIVER'] = str(Path(__file__).with_name('codex-dom.cjs').resolve())
        policy = source.get('NANH_DESKTOP_QUALIFICATION_NAMESPACE_POLICY', 'default')
        if policy not in {'default', 'scoped-apparmor-userns'}:
            raise ValueError('namespace policy is invalid')
        environment.update(NANH_DESKTOP_QUALIFICATION_MODE=mode,
                           NANH_DESKTOP_QUALIFICATION_NAMESPACE_POLICY=policy,
                           NANH_DESKTOP_RENDERER_APP=app,
                           NANH_DESKTOP_RENDERER_DRIVER=str(Path(__file__).with_name('observe-renderer.cjs').resolve()))
    else:
        raise ValueError('qualification backend is unavailable')
    return environment


def run(args):
    envelope(args.app, args.platform, 'aarch64' if args.platform == 'macos' else 'x86_64', args.source_sha)
    architecture = 'aarch64' if args.platform == 'macos' else 'x86_64'
    selected = cell(args.app, args.platform, architecture)
    if selected['backend'] == 'pending':
        raise ValueError('qualification backend is unavailable')
    frozen_hash = digest(args.frozen)
    manifest = read_frozen_manifest(args.frozen, [args.app], args.platform, architecture, 'qwen3.6')
    if manifest['apps'][0]['status'] != 'frozen':
        raise ValueError('official frozen application is unavailable')
    if os.environ.get('NANH_CLAUDE_MAC_PROFILE_POLICY') is not None:
        release = manifest['apps'][0]
        if (args.app != 'claude-desktop' or args.platform != 'macos'
                or release.get('version') != '2.19675.0'
                or release.get('digest') != 'sha256:86f1460ca694313223a0b524da4f411bbccf6531c2271698d1ffc29a2131e392'):
            raise ValueError('Claude native profile trial requires the inspected official release')
    if os.environ.get('NANH_CLAUDE_WINDOWS_PROFILE_POLICY') is not None:
        release = manifest['apps'][0]
        if (args.app != 'claude-desktop' or args.platform != 'windows'
                or release.get('version') != '2.19675.0'
                or release.get('digest') != 'sha256:8355c3d28aa08d2e8d841596b41abce0a4fc3805cc9d74f6836d42176ab6b0f9'):
            raise ValueError('claude-windows-release-mismatch')
    prepared = bounded_json(args.prepared)
    launcher = args.real_nanh if args.app == 'zed-desktop' else (
        Path(os.environ['FEASIBILITY_HERMES_LAUNCHER']) if args.platform == 'windows'
        else Path(__file__).with_name('nanh-shim.py'))
    if (prepared.get('schemaVersion') != 2 or prepared.get('platform') != args.platform
            or prepared.get('architecture') != architecture
            or (prepared.get('checker') or {}).get('sha256') != digest(args.checker)
            or (prepared.get('nanh') or {}).get('sha256') != digest(launcher)
            or prepared.get('frozen') != {'sha256': frozen_hash, 'model': 'qwen3.6'}):
        raise ValueError('prepared identities differ')
    apps = prepared.get('apps', [])
    require_prepared_app(apps, args.app)
    executable = (apps[0].get('executable') or {}).get('path')
    if not isinstance(executable, str) or not Path(executable).is_absolute():
        raise ValueError('prepared executable identity is missing')
    if digest(executable) != apps[0]['executable'].get('sha256'):
        raise ValueError('prepared executable changed')
    phase_call('preparation-directory', lambda: ensure_private_directory(args.directory, reusable=True))
    facts = args.directory.resolve() / 'qualification-facts'
    phase_call('preparation-directory', lambda: ensure_private_directory(facts))
    report = args.directory.resolve() / 'report.json'
    if report.exists() or report.is_symlink():
        raise ValueError('report destination already exists')
    environment = qualification_environment(args.app, facts, args.real_nanh, executable)
    if os.environ.get('NANH_ZED_RETRY_POINT') is not None:
        placement = os.environ['NANH_ZED_RETRY_POINT']
        if (args.app != 'zed-desktop' or args.platform != 'linux'
                or os.environ.get('NANH_ZED_RETRY_ENTRY_TRACE') != '1'
                or placement not in ('left-quarter', 'right-quarter')):
            raise ValueError('Zed diagnostic point policy differs')
        environment['NANH_ZED_RETRY_POINT'] = placement
    release = manifest['apps'][0]
    subtree_policy = hermes_retry_subtree_policy(args.app, args.platform, release)
    if subtree_policy is not None:
        environment['FEASIBILITY_HERMES_RETRY_SUBTREE_SOURCE'] = subtree_policy
    if environment.get('NANH_CLAUDE_WINDOWS_FRESH_PROFILE') == '1':
        # Frozen release, prepared executable and bootstrap have all been checked.
        environment['NANH_CLAUDE_WINDOWS_SOURCE_POLICY'] = 'official-2.19675.0-97910a066871'
    if os.environ.get('NANH_ZED_PANEL_LAYOUT') is not None:
        if args.app != 'zed-desktop' or args.platform != 'linux':
            raise ValueError('Zed panel layout platform differs')
        validate_zed_panel_release(release, digest(Path(executable)))
        requested = os.environ['NANH_ZED_PANEL_LAYOUT']
        if requested not in {'fixed-wide', 'fixed-wide-compact'}:
            raise ValueError('Zed panel layout trial differs')
        environment['NANH_ZED_PANEL_LAYOUT'] = requested
        environment['NANH_ZED_PANEL_SOURCE_POLICY'] = 'official-1.22.0'
    if os.environ.get('NANH_ZED_SCREEN_POLICY') is not None:
        if (os.environ['NANH_ZED_SCREEN_POLICY'] != 'height-1536'
                or environment.get('NANH_ZED_PANEL_LAYOUT') != 'fixed-wide'
                or environment.get('NANH_ZED_PANEL_SOURCE_POLICY') != 'official-1.22.0'):
            raise ValueError('Zed screen source differs')
        environment['NANH_ZED_SCREEN_POLICY'] = 'height-1536'


    if (args.app == 'claude-desktop' and args.platform == 'linux'
            and release.get('version') == '2.9939.4'
            and release.get('digest') == 'sha256:3cfddb23bf2911e05e27b4ed3856b8e795df94643b2c35b59deb317cf995bca0'
            and environment.get('NANH_DESKTOP_QUALIFICATION_MODE') == 'startup-baseline'):
        environment['NANH_CLAUDE_LINUX_SOURCE_POLICY'] = 'official-2.9939.4'
        environment['FEASIBILITY_CLAUDE_VISIBILITY_DRIVER'] = str(
            Path(__file__).with_name('claude-atspi-visibility.py').resolve(strict=True))
    if environment.get('NANH_CLAUDE_LINUX_NATIVE_CHAT') is not None:
        if environment.get('NANH_CLAUDE_LINUX_SOURCE_POLICY') != 'official-2.9939.4':
            raise ValueError('Claude Linux native Chat source differs')
        environment['FEASIBILITY_CLAUDE_CHAT_DRIVER'] = str(
            Path(__file__).with_name('claude-atspi-chat.py').resolve(strict=True))
    if os.environ.get('NANH_CLAUDE_LINUX_CHAT_ONLY') is not None:
        if environment.get('NANH_CLAUDE_LINUX_SOURCE_POLICY') != 'official-2.9939.4':
            raise ValueError('Claude Linux Chat-only source differs')
        environment['NANH_CLAUDE_LINUX_CHAT_ONLY'] = '1'
    if environment.get('NANH_CLAUDE_LINUX_MCP_FIXTURE') is not None:
        if environment.get('NANH_CLAUDE_LINUX_SOURCE_POLICY') != 'official-2.9939.4':
            raise ValueError('Claude Linux read fixture source differs')
    if environment.get('NANH_CODEX_PROJECT_POLICY') is not None:
        if args.app != 'chatgpt-desktop' or args.platform not in CODEX_PROJECT_RELEASES:
            raise ValueError('Codex native project trial platform differs')
        validate_codex_project_release(manifest['apps'][0], digest(Path(executable)), args.platform)
        environment['NANH_CODEX_PROJECT_ARTIFACT_SHA256'] = CODEX_PROJECT_RELEASES[args.platform][0]
    expected_os = {'macos': ('macOS', 'darwin'), 'linux': ('Linux', 'linux'), 'windows': ('Windows', 'win32')}[args.platform]
    if environment.get('RUNNER_OS') != expected_os[0] or sys.platform != expected_os[1]:
        raise ValueError('host platform differs')
    command = [str(args.checker), 'run', '--app', args.app, '--model', 'qwen3.6',
               '--yes', '--non-interactive', '--ephemeral', '--mode', CHECKER_MODE,
               '--session', 'github-hosted', '--verification', 'semantic-only',
               '--prepared', str(args.prepared), '--output', str(report)]
    try:
        def execute_session():
            trace = (ZedRetryTrace(executable, facts)
                     if args.app == 'zed-desktop' and args.platform == 'linux'
                     and os.environ.get('NANH_ZED_RETRY_ENTRY_TRACE') == '1' else nullcontext())
            foreground = (prepare_windows_foreground(facts)
                          if args.app == 'claude-desktop' and args.platform == 'windows'
                          else nullcontext())
            with foreground, trace:
                if isinstance(trace, ZedRetryTrace) and trace.receipt['status'] == 'attached':
                    environment['NANH_ZED_RETRY_TRACE_MARKERS'] = str(trace.markers)
                return phase_call('checker-execution', lambda: execute_with_diagnostics(
                    command, args.directory, facts, args.platform, args.source_sha, environment))
        setup_phase = (args.app == 'claude-desktop' and args.platform == 'windows')
        status = phase_call('foreground-setup', execute_session) if setup_phase else execute_session()
        if report.exists():
            def validate_report():
                report_hash = digest(report)
                subprocess.run([str(args.checker), 'validate-report', str(report)], env=environment,
                               timeout=30, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, check=True)
                if digest(report) != report_hash:
                    raise ValueError('report changed during validation')
                checked = bounded_json(report, 65536)
                if (checked.get('schemaVersion') != 3 or checked.get('platform') != args.platform
                        or checked.get('architecture') != architecture
                        or (checked.get('nanHarness') or {}).get('sha256') != digest(launcher)
                        or len(checked.get('results', [])) != 1
                        or checked['results'][0].get('app') != args.app):
                    raise ValueError('validated report identity differs')
            phase_call('report-validation', validate_report)
        else:
            raise ValueError('qualification report is absent')
        return 0 if status == 0 else 1
    finally:
        if digest(args.frozen) != frozen_hash:
            raise ValueError('frozen manifest changed during qualification')


def execute_with_diagnostics(command, directory, facts, platform, source_sha, environment):
    """Publish closed observations even when executor cleanup or its deadline fails."""
    capture = Capture(platform)
    completed = False
    try:
        status = private_command(command, directory, timeout=1200, allow_failure=True,
                                 environment=environment, diagnostic_callback=capture.observe)
        completed = True
        return status
    finally:
        try:
            write_json(facts / 'native-diagnostics.json', dict(schemaVersion=1, sourceSha=source_sha,
                       platform=platform, events=capture.events, invalidEvents=capture.invalid))
        except Exception:
            # Publication must not replace an already pending executor failure.
            # Without that failure, a publication error remains an error.
            if completed:
                raise


def publish_runner_failure(args, category, preparation_reason=None, *, phase=None, error=None):
    """Replace only the same-commit pending envelope with a closed failure fact."""
    if (os.environ.get('GITHUB_ACTIONS') != 'true'
            or os.environ.get('RUNNER_ENVIRONMENT') != 'github-hosted'):
        return
    try:
        directory = args.directory
        if not directory.is_absolute() or any(p.is_symlink() or not p.is_dir()
                or getattr(p, 'is_junction', lambda: False)() for p in (directory, *directory.parents)):
            return
        architecture = 'aarch64' if args.platform == 'macos' else 'x86_64'
        pending = envelope(args.app, args.platform, architecture, args.source_sha)
        output = directory / 'qualification.json'
        if bounded_json(output, 65536) != pending:
            return
        fact = dict(schemaVersion=1, mechanism='qualification-runner-failure',
                    diagnosticsOnly=True, errorCategory=category)
        from desktop_qualification import RUNNER_FAILURES
        if category not in RUNNER_FAILURES:
            return
        if preparation_reason is not None:
            if (category != 'prepared-app-unavailable' or type(preparation_reason) is not str
                    or preparation_reason not in PREPARATION_FAILURES):
                return
            fact['preparationReason'] = preparation_reason
        if phase is not None:
            if phase not in RUNNER_PHASES or error is None:
                return
            fact.update(phase=phase, errorType=closed_exception_type(error), errno=closed_errno(error))
            stage = getattr(error, 'nanh_foreground_stage', None)
            if phase == 'foreground-setup' and stage in FOREGROUND_FAILURE_STAGES:
                winerror = getattr(error, 'nanh_foreground_winerror', None)
                fact.update(foregroundStage=stage, foregroundWinError=(
                    winerror if type(winerror) is int and 0 <= winerror <= 65535 else None))
        pending['semanticObservations'] = [fact]
        write_json(output, pending)
    except (OSError, ValueError, TypeError, RuntimeError):
        # A diagnostic never replaces the original execution failure.
        return


# Only these native interaction failures prove that no prompt was submitted.
RETRYABLE_REASONS = {'timeout', 'focus-changed', 'window-changed', 'window-occluded',
                     'application-exited', 'selector-not-matched', 'action-unsupported'}


def closed_exception_type(error):
    if isinstance(error, OSError):
        return 'os-error'
    if isinstance(error, subprocess.SubprocessError):
        return 'subprocess-error'
    if isinstance(error, RuntimeError):
        return 'runtime-error'
    if isinstance(error, ValueError):
        return 'value-error'
    return 'unknown'


def closed_errno(error):
    value = getattr(error, 'errno', None)
    return value if type(value) is int and 0 < value < 256 else None


def phase_call(phase, operation):
    try:
        return operation()
    except (OSError, RuntimeError, subprocess.SubprocessError) as error:
        # Preserve the original exception class and cleanup boundary for callers;
        # only the closed phase label is attached for the outer publisher.
        try:
            if getattr(error, '_nanh_runner_phase', None) not in RUNNER_PHASES:
                error._nanh_runner_phase = phase
        except Exception:
            pass
        raise


def retryable_qualification(result):
    """Strict policy: a cleaned session may retry only when nothing was submitted."""
    probes = result.get('probes', [])
    failed = [probe for probe in probes if probe.get('status') != 'passed']
    observations = result.get('semanticObservations', [])
    readiness_timeout = (result.get('app') == 'hermes-desktop' and result.get('platform') == 'windows'
                         and any(item.get('mechanism') == 'hermes-windows-catalog-readiness'
                                 and item.get('errorCategory') == 'menu-timeout' for item in observations))
    control_changes = [item for item in observations
                       if item.get('mechanism') == 'hermes-windows-catalog-readiness'
                       and item.get('errorCategory') == 'onboarding-control-replaced'
                       and item.get('onboardingCustodyVerified') is True]
    readiness_control_change = (result.get('app') == 'hermes-desktop' and result.get('platform') == 'windows'
                                and len(control_changes) == 1
                                and sum(probe.get('status') == 'blocked' for probe in failed) == 1)
    # The checker stops on a window guard and leaves later probes unstarted.
    # Retry the whole cleaned session, never resume the changed window.
    window_interruption = next((index for index, probe in enumerate(probes)
                                if probe in [dict(status='blocked', reason=reason, steps=[])
                                             for reason in ('window-changed', 'focus-changed')]), None)
    interrupted_tail = (window_interruption is not None
                        and all(probe == dict(status='blocked', reason='not-run', steps=[])
                                for probe in probes[window_interruption + 1:]))
    return (result.get('reason') == 'incomplete-acceptance'
            and result.get('appCleanup') == 'passed'
            and result.get('globalCleanup') == 'passed'
            and len(probes) == 3 and bool(failed)
            and all(probe.get('status') == 'passed'
                    or (probe.get('status') == 'failed' and probe.get('reason') in RETRYABLE_REASONS)
                    or (interrupted_tail and index >= window_interruption)
                    or (readiness_timeout and probe.get('status') == 'blocked'
                        and probe.get('reason') == 'timeout' and probe.get('steps') == [])
                    or (readiness_control_change and probe.get('status') == 'blocked'
                        and probe.get('reason') == 'selector-not-matched' and probe.get('steps') == []) for index, probe in enumerate(probes))
            and all(item.get('clipboardCleanup', 'passed') == 'passed' for item in observations)
            and all(item.get('restored') is True for item in observations
                    if item.get('mechanism') == 'windows-foreground-session'))


def deterministic_retry_basis(result):
    """Return why a blocked attempt may get another complete cleaned session.

    `no-submission` proves no prompt reached the provider and is the only basis
    that would stay safe against a live provider. `deterministic-replay` covers
    every other blocked attempt, and exists only because this runner never
    enables NaN calls: the replayed prompt reaches the scripted local provider.
    Cleanup is checked separately; this basis never grants a retry on its own.
    """
    if retryable_qualification(result):
        return 'no-submission'
    probes = result.get('probes', [])
    observations = result.get('semanticObservations', [])
    if (CHECKER_MODE != 'deterministic' or result.get('evidenceMode') != 'deterministic'
            or result.get('reason') != 'incomplete-acceptance' or len(probes) != 3
            or all(probe.get('status') == 'passed' for probe in probes)
            # A cancellation is an operator decision, not an interaction flake.
            or any(probe.get('reason') == 'cancelled' for probe in probes)
            # Neither the clipboard nor the foreground lock has a recovery path.
            or any(item.get('clipboardCleanup', 'passed') != 'passed' for item in observations)
            or any(item.get('restored') is not True for item in observations
                   if item.get('mechanism') == 'windows-foreground-session')):
        return None
    return 'deterministic-replay'


def cleanup_proven(result):
    return result.get('appCleanup') == 'passed' and result.get('globalCleanup') == 'passed'


def recover_attempt(args):
    """Run the checker's own recovery for the last run; True only when it succeeds."""
    run_id = bounded_json(args.directory / 'report.json', 65536).get('runId')
    if type(run_id) is not str or not RUN_ID.fullmatch(run_id):
        return False
    # The same allowlisted session selects the same checker state directory.
    environment = {key: value for key, value in os.environ.items() if key in SESSION_ENV}
    return private_command([str(args.checker), 'cleanup', run_id], args.directory, timeout=300,
                           allow_failure=True, environment=environment) == 0


def run_attempts(args):
    if args.attempts == 1:
        return phase_call('run', lambda: run(args))
    if args.app != 'claude-desktop' or args.platform != 'windows':
        return run_attempt_sequence(args)

    # Windows refuses to change the timeout once this process can no longer take
    # the foreground, as after a first attempt. Hold it across every attempt: each
    # attempt then finds it already zero, and the final receipt proves restoration.
    def hold_foreground():
        with prepare_windows_foreground(args.directory / 'qualification-facts'):
            return run_attempt_sequence(args)
    return phase_call('foreground-setup', hold_foreground)


def run_attempt_sequence(args):
    history = args.directory / 'attempts'
    phase_call('history-directory', lambda: ensure_private_directory(history))
    launcher = args.real_nanh if args.app == 'zed-desktop' else (
        Path(os.environ['FEASIBILITY_HERMES_LAUNCHER']) if args.platform == 'windows'
        else Path(__file__).with_name('nanh-shim.py'))
    for attempt in range(1, args.attempts + 1):
        # Exceptions (including process cleanup and provenance failures) never retry.
        status = phase_call('run', lambda: run(args))
        result = phase_call('reduce-report', lambda: reduce_report(app=args.app, platform=args.platform,
            architecture='aarch64' if args.platform == 'macos' else 'x86_64',
            source_sha=args.source_sha, model='qwen3.6', frozen=args.frozen,
            prepared=args.prepared, checker=args.checker, launcher=launcher,
            real_nanh=args.real_nanh, report=args.directory / 'report.json',
            facts=args.directory / 'qualification-facts'))
        record = history / f'attempt-{attempt}.json'
        phase_call('write-attempt', lambda: write_json(record, result))
        print(f'Desktop qualification attempt {attempt}/{args.attempts}: {result["outcome"]}', flush=True)
        if status == 0 and result['outcome'] == 'passed':
            return 0
        # The attempt record keeps its own reasons; the retry decision is added
        # beside them so earlier failures stay visible as flake evidence.
        basis = deterministic_retry_basis(result) if result['outcome'] != 'passed' else None
        recovery = None
        if basis is None:
            decision = 'ineligible'
        elif attempt == args.attempts:
            decision = 'attempt-limit'
        elif cleanup_proven(result):
            decision, recovery = 'retried', 'not-needed'
        else:
            # Never retry on top of unproven state: only the checker's own
            # recovery can establish it, and its failure stops as before.
            recovered = phase_call('attempt-recovery', lambda: recover_attempt(args))
            decision, recovery = ('retried', 'recovered') if recovered else ('recovery-failed', 'failed')
        retry = dict(decision=decision, basis=basis, recovery=recovery)
        phase_call('write-attempt', lambda: write_json(record, {**result, 'retry': retry}))
        if decision != 'retried':
            return 1
        print(f'Desktop qualification attempt {attempt}/{args.attempts}: retrying '
              f'({basis}; cleanup {recovery})', flush=True)
        # Retain private evidence locally. Only the closed reductions are uploaded.
        archive = args.directory / f'private-attempt-{attempt}'
        phase_call('archive-directory', lambda: ensure_private_directory(archive))
        phase_call('archive-report', lambda: (args.directory / 'report.json').rename(archive / 'report.json'))
        phase_call('archive-facts', lambda: (args.directory / 'qualification-facts').rename(archive / 'qualification-facts'))
        phase_call('retry-delay', lambda: time.sleep(5 * attempt))
    return 1


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--app', choices=APPS, required=True)
    parser.add_argument('--platform', choices=['linux', 'macos', 'windows'], required=True)
    parser.add_argument('--source-sha', required=True)
    parser.add_argument('--release-tag')
    parser.add_argument('--attempts', type=int, choices=range(1, 4), default=1)
    for name in ('checker', 'real-nanh', 'prepared', 'frozen', 'directory'):
        parser.add_argument('--' + name, type=Path, required=True)
    args = parser.parse_args()
    for name in ('checker', 'real_nanh', 'prepared', 'frozen', 'directory'):
        setattr(args, name, getattr(args, name).absolute())
    try:
        return run_attempts(args)
    except ValueError as error:
        categories = {
            'Windows ownership helper is missing': 'windows-ownership-helper-missing',
            'Windows ownership helper is invalid': 'windows-ownership-helper-invalid',
            'prepared identities differ': 'prepared-identity-mismatch',
            'prepared app is unavailable': 'prepared-app-unavailable',
            'prepared executable identity is missing': 'prepared-executable-missing',
            'prepared executable changed': 'prepared-executable-changed',
            'host platform differs': 'host-platform-mismatch',
            'qualification backend is unavailable': 'backend-unavailable',
            'official frozen application is unavailable': 'frozen-app-unavailable',
            'qualification report is absent': 'report-absent',
            'Codex project trial requires the inspected official release': 'codex-project-release-mismatch',
            'Claude persist owner diagnostic is unavailable': 'claude-persist-policy-invalid',
            'Claude persist owner source differs': 'claude-persist-source-mismatch',
            **{category: category for category in (
                'claude-windows-executable-invalid', 'claude-windows-bootstrap-invalid',
                'claude-windows-bootstrap-mismatch', 'claude-windows-release-mismatch',
                'claude-windows-policy-invalid')},
        }
        category = categories.get(str(error), 'invalid-preflight')
        publish_runner_failure(args, category,
                               error.reason if isinstance(error, PreparedAppUnavailable) else None)
        raise SystemExit('desktop qualification failed: ' + category) from None
    except (OSError, RuntimeError, subprocess.SubprocessError) as error:
        phase = getattr(error, '_nanh_runner_phase', None)
        if phase not in RUNNER_PHASES:
            phase = None
        publish_runner_failure(
            args, 'execution-failed',
            phase=phase,
            error=error,
        )
        raise SystemExit('desktop qualification failed; private evidence retained') from None


if __name__ == '__main__':
    raise SystemExit(main())
