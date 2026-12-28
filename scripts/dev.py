#!/usr/bin/env python3
"""Rebuild and restart the development game when its source changes."""
import fcntl
import os
import plistlib
from pathlib import Path
import shutil
import signal
import subprocess
import sys
import time

ROOT = Path(__file__).resolve().parents[1]
DEV = ROOT / 'target' / 'dev'


def fingerprint():
    paths = [ROOT / 'Cargo.toml', ROOT / 'Cargo.lock', ROOT / 'build.rs']
    paths.extend((ROOT / 'src').rglob('*'))
    paths.extend((ROOT / 'assets').rglob('*'))
    paths.extend((ROOT / 'vendor').rglob('*'))
    return tuple((str(p), p.stat().st_mtime_ns, p.stat().st_size)
                 for p in sorted(paths) if p.is_file())


def stop(process):
    if process is not None and process.poll() is None:
        process.terminate()
        try:
            process.wait(timeout=5)
        except subprocess.TimeoutExpired:
            process.kill()
            process.wait()


def main():
    DEV.mkdir(parents=True, exist_ok=True)
    with (DEV / 'watch.lock').open('w') as lock:
        try:
            fcntl.flock(lock, fcntl.LOCK_EX | fcntl.LOCK_NB)
        except BlockingIOError:
            print('CIC development watcher is already running.', flush=True)
            return 1
        return watch()


def watch():
    game = build = None
    observed = fingerprint()
    changed_at = time.monotonic() - 1
    pending = True
    env = dict(os.environ, CIC_DRAFT_PATH=str(DEV / 'controller.cic'))
    executable = DEV / 'cic'
    if sys.platform == 'darwin':
        # A stable app bundle gives the development window a native identity.
        contents = DEV / 'CIC.app' / 'Contents'
        (contents / 'MacOS').mkdir(parents=True, exist_ok=True)
        with (contents / 'Info.plist').open('wb') as info:
            plistlib.dump({'CFBundleExecutable': 'cic',
                          'CFBundleIdentifier': 'local.clockwork.development',
                          'CFBundleName': 'CIC Development',
                          'CFBundlePackageType': 'APPL',
                          'NSHighResolutionCapable': True}, info)
        executable = contents / 'MacOS' / 'cic' 
    print('CIC development watcher: save source to rebuild; close the game or press Ctrl+C to stop.', flush=True)
    try:
        while True:
            current = fingerprint()
            if current != observed:
                observed = current
                changed_at = time.monotonic()
                pending = True
            if game is not None and game.poll() is not None:
                print('Game closed. Stopping the development watcher.', flush=True)
                return 0
            if build is not None and build.poll() is not None:
                success = build.returncode == 0
                build = None
                # Cargo may create or update the lockfile during a build.
                if success and not pending:
                    temporary = executable.with_name('cic.next')
                    shutil.copy2(ROOT / 'target' / 'debug' / 'cic', temporary)
                    stop(game)
                    temporary.replace(executable)
                    game = subprocess.Popen([str(executable), *sys.argv[1:]], cwd=ROOT, env=env)
                    print(f'Build ready. Game PID {game.pid}. Draft preserved; encounter restarted.', flush=True)
                elif not success:
                    print('Build failed. Keeping the current game; save a correction to retry.', flush=True)
            if pending and build is None and time.monotonic() - changed_at >= 0.4:
                pending = False
                print('Building CIC…', flush=True)
                build = subprocess.Popen(['cargo', 'build', '--bin', 'cic'], cwd=ROOT)
            time.sleep(0.2)
    except KeyboardInterrupt:
        return 0
    finally:
        stop(build)
        stop(game)


if __name__ == '__main__':
    signal.signal(signal.SIGTERM, lambda *_: (_ for _ in ()).throw(KeyboardInterrupt()))
    raise SystemExit(main())
