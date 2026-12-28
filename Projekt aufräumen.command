#!/usr/bin/env python3
"""Remove selected, regenerable files from this project after confirmation."""
from pathlib import Path
import shutil
import subprocess
import sys

ROOT = Path(__file__).resolve().parent
GROUPS = {
    '1': ('Caches und lokale Debug-Builds', [
        ('src-tauri/target/debug', 'Rust-Debug-Build; wird neu kompiliert'),
        ('node_modules/.vite', 'Vite-Cache; wird neu erstellt'),
        ('node_modules/.vite-temp', 'Temporäre Vite-Dateien'),
        ('dist', 'Frontend-Build; wird neu erstellt'),
        ('coverage', 'Testabdeckung; wird neu erstellt'),
    ]),
    '2': ('Node-Abhängigkeiten', [
        ('node_modules', 'Danach ist npm install erforderlich'),
    ]),
}


def size(path):
    result = subprocess.run(['/usr/bin/du', '-sh', str(path)], capture_output=True, text=True)
    return result.stdout.split('\t', 1)[0] if result.returncode == 0 else 'Größe unbekannt'


def main():
    print('Page Reader – Projekt aufräumen')
    print(f'Projekt: {ROOT}')
    print('Bitte die App und laufende Builds vorher beenden.\n')
    print('1: Caches und Debug-Builds löschen')
    print('2: Zusätzlich auch Node-Abhängigkeiten löschen')
    print('0: Abbrechen')
    choice = input('\nAuswahl [0/1/2]: ').strip()
    if choice not in ('1', '2'):
        print('Abgebrochen. Es wurde nichts gelöscht.')
        return
    items = GROUPS['1'][1] + (GROUPS['2'][1] if choice == '2' else [])
    # If node_modules is selected, its Vite caches are included in that folder.
    if choice == '2':
        items = [(name, note) for name, note in items if not name.startswith('node_modules/')]
    selected = []
    for name, note in items:
        path = ROOT / name
        # Do not follow a symlink at any component in a deletion path.
        if any((ROOT.joinpath(*Path(name).parts[:i])).is_symlink() for i in range(1, len(Path(name).parts) + 1)):
            print(f'Übersprungen (symbolischer Link): {name}')
        elif path.is_dir():
            selected.append((path, name))
            print(f'  {size(path):>10}  {name} – {note}')
    if not selected:
        print('Keine passenden Dateien gefunden.')
        return
    print('\nRelease- und Windows-Builds, Projektdateien und persönliche Daten bleiben erhalten.')
    if input('Diese Verzeichnisse endgültig löschen? [ja/NEIN]: ').strip().lower() != 'ja':
        print('Abgebrochen. Es wurde nichts gelöscht.')
        return
    failed = False
    for path, name in selected:
        try:
            shutil.rmtree(path)
            print(f'Gelöscht: {name}')
        except OSError as error:
            failed = True
            print(f'Konnte {name} nicht vollständig löschen: {error}')
    print('Aufräumen abgeschlossen.' if not failed else 'Aufräumen mit Fehlern abgeschlossen.')
    if choice == '2':
        print('Vor dem nächsten Start im Projektordner npm install ausführen.')


if __name__ == '__main__':
    try:
        main()
    except (EOFError, KeyboardInterrupt):
        print('\nAbgebrochen.')
    if sys.stdin.isatty():
        try:
            input('\nZum Schließen die Eingabetaste drücken …')
        except (EOFError, KeyboardInterrupt):
            pass
