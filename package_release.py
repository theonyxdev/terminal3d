"""Builds the release archives from the already built binaries.

    cargo build --release
    cargo build --release --target x86_64-unknown-linux-musl
    python package_release.py   ->  dist/*.zip, dist/*.tar.gz, dist/SHA256SUMS.txt
"""
import hashlib
import io
import re
import tarfile
import zipfile
from pathlib import Path

HERE = Path(__file__).resolve().parent
VERSION = re.search(r'^version = "(.+)"', (HERE / 'Cargo.toml').read_text(), re.M).group(1)
DIST = HERE / 'dist'
DIST.mkdir(exist_ok=True)
DOCS = ['README.md', 'LICENSE']
# example models and the sky (the program finds .obj in models/ next to itself), with their colours and licenses
MODELS = sorted(p for p in (HERE / 'models').iterdir() if p.suffix in ('.obj', '.mtl', '.hdr', '.md'))

win = f'terminal3d-v{VERSION}-windows-x86_64'
with zipfile.ZipFile(DIST / f'{win}.zip', 'w', zipfile.ZIP_DEFLATED) as z:
    z.write(HERE / 'target/release/terminal3d.exe', f'{win}/terminal3d.exe')
    for d in DOCS:
        z.write(HERE / d, f'{win}/{d}')
    for m in MODELS:
        z.write(m, f'{win}/models/{m.name}')

lin = f'terminal3d-v{VERSION}-linux-x86_64'
with tarfile.open(DIST / f'{lin}.tar.gz', 'w:gz') as t:
    def add(src: Path, name: str, mode: int) -> None:
        data = src.read_bytes()
        info = tarfile.TarInfo(f'{lin}/{name}')
        info.size, info.mode, info.mtime = len(data), mode, int(src.stat().st_mtime)
        t.addfile(info, io.BytesIO(data))
    add(HERE / 'target/x86_64-unknown-linux-musl/release/terminal3d', 'terminal3d', 0o755)   # executable bit set here, not on Windows disk
    for d in DOCS:
        add(HERE / d, d, 0o644)
    for m in MODELS:
        add(m, f'models/{m.name}', 0o644)

sums = [f'{hashlib.sha256((DIST / n).read_bytes()).hexdigest()}  {n}' for n in (f'{win}.zip', f'{lin}.tar.gz')]
(DIST / 'SHA256SUMS.txt').write_text('\n'.join(sums) + '\n', encoding='ascii', newline='\n')
print('\n'.join(sums))
