"""Temporary foreground timeout policy for a disposable hosted Windows desktop."""
from contextlib import contextmanager
import ctypes
from ctypes import wintypes
import os
from pathlib import Path
import sys

from cell import write_json


def _api_failure(message):
    # The Windows error code is a closed numeric fact; it never carries text.
    error = RuntimeError(message)
    error.nanh_foreground_winerror = ctypes.get_last_error()
    return error


class ForegroundTimeout:
    def __init__(self):
        self.spi = ctypes.WinDLL('user32', use_last_error=True).SystemParametersInfoW
        self.spi.argtypes = [wintypes.UINT, wintypes.UINT, ctypes.c_void_p, wintypes.UINT]
        self.spi.restype = wintypes.BOOL

    def read(self):
        value = wintypes.DWORD()
        if not self.spi(0x2000, 0, ctypes.byref(value), 0):
            raise _api_failure('foreground timeout query failed')
        return value.value

    def set(self, value):
        # pvParam is the timeout itself for SET, not a pointer to a DWORD.
        # Flags zero neither persists the value nor broadcasts a setting change.
        if not self.spi(0x2001, 0, ctypes.c_void_p(value), 0):
            raise _api_failure('foreground timeout update failed')


@contextmanager
def prepare(facts):
    if (sys.platform != 'win32' or os.environ.get('GITHUB_ACTIONS') != 'true'
            or os.environ.get('RUNNER_ENVIRONMENT') != 'github-hosted'
            or os.environ.get('RUNNER_OS') != 'Windows'):
        raise ValueError('foreground preparation requires hosted Windows')
    receipt = dict(schemaVersion=1, mechanism='windows-foreground-session',
                   diagnosticsOnly=True, stage='read', originalTimeoutMs=None,
                   prepared=False, restored=False, failureStage=None)
    api = None
    original = None
    changed = False
    failure = None
    try:
        api = ForegroundTimeout()
        original = api.read()
        receipt['originalTimeoutMs'] = original
        receipt['stage'] = 'prepare'
        if original != 0:
            # Even a failed SET is followed by restoration: do not assume it
            # could not have changed state before reporting failure.
            changed = True
            api.set(0)
        receipt['stage'] = 'verify'
        if api.read() != 0:
            raise RuntimeError('foreground timeout preparation unverified')
        receipt.update(prepared=True, stage='running')
        yield
    except (OSError, RuntimeError, ValueError) as error:
        receipt['failureStage'] = receipt['stage']
        _attach_stage(error, receipt['stage'])
        failure = error
        raise
    finally:
        try:
            if original is not None:
                receipt['stage'] = 'restore'
                if changed:
                    api.set(original)
                if api.read() != original:
                    raise RuntimeError('foreground timeout restoration unverified')
                receipt['restored'] = True
                if receipt['prepared']:
                    receipt['stage'] = 'completed'
        except (OSError, RuntimeError, ValueError) as error:
            if receipt['failureStage'] is None:
                receipt['failureStage'] = 'restore'
            if failure is not None:
                # This error replaces the first one, so it must carry its facts.
                error.nanh_foreground_winerror = getattr(failure, 'nanh_foreground_winerror', None)
                _attach_stage(error, failure.nanh_foreground_stage)
            _attach_stage(error, 'restore')
            raise
        finally:
            # A session held across attempts can end before its facts exist.
            if Path(facts).is_dir():
                write_json(Path(facts) / 'windows-foreground-session.json', receipt)


def _attach_stage(error, stage):
    # Preserve the first failing stage.
    if getattr(error, 'nanh_foreground_stage', None) is None:
        try:
            error.nanh_foreground_stage = stage
        except AttributeError:
            pass
