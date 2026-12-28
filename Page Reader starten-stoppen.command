#!/usr/bin/env python3
"""Start or stop this checkout's Tauri development session."""
import hashlib
import json
import os
from pathlib import Path
import signal
import subprocess
import sys
import tempfile
import time

project = Path(__file__).resolve().parent
state_dir = Path(tempfile.gettempdir()) / ('page-reader-dev-' + hashlib.sha256(str(project).encode()).hexdigest()[:16])
state_dir.mkdir(mode=0o700, exist_ok=True)
state_file = state_dir / 'process.json'
log_file = state_dir / 'dev.log'


def process_start(pid):
    result = subprocess.run(['/bin/ps', '-p', str(pid), '-o', 'lstart='], capture_output=True, text=True)
    return result.stdout.strip() if result.returncode == 0 else ''


def main():
    try:
        state = json.loads(state_file.read_text())
        pid = int(state['pid'])
        if state['started'] and process_start(pid) == state['started'] and os.getpgid(pid) == pid:
            os.killpg(pid, signal.SIGTERM)
            state_file.unlink(missing_ok=True)
            print('Page Reader wird beendet.')
            return
    except (OSError, ValueError, KeyError, json.JSONDecodeError):
        pass
    state_file.unlink(missing_ok=True)
    if not (project / 'node_modules' / '.bin' / 'tauri').exists():
        print('Abhängigkeiten fehlen. Bitte im Projektordner einmal „npm install“ ausführen.')
        return
    env = os.environ.copy()
    env['PATH'] = os.pathsep.join([str(Path.home() / '.cargo/bin'), '/opt/homebrew/bin', '/usr/local/bin', env.get('PATH', '/usr/bin:/bin')])
    print('Page Reader wird gestartet. Der erste Start kann etwas dauern …')
    with log_file.open('w') as log:
        try:
            process = subprocess.Popen(['npm', 'run', 'tauri', 'dev'], cwd=project, env=env,
                                       stdin=subprocess.DEVNULL, stdout=log, stderr=subprocess.STDOUT,
                                       start_new_session=True)
        except OSError as error:
            print(f'Start fehlgeschlagen: {error}')
            return
    started = process_start(process.pid)
    if not started:
        print(f'Start fehlgeschlagen. Details: {log_file}')
        return
    state_file.write_text(json.dumps({'pid': process.pid, 'started': started}))
    time.sleep(2)
    if process.poll() is not None:
        state_file.unlink(missing_ok=True)
        print(f'Start fehlgeschlagen. Details: {log_file}')
    else:
        print('Der Start läuft im Hintergrund. Zum Stoppen diese Datei erneut doppelklicken.')
        print(f'Protokoll: {log_file}')


if __name__ == '__main__':
    main()
    if sys.stdin.isatty():
        input('Zum Schließen dieses Fensters die Eingabetaste drücken …')
