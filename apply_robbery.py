from pathlib import Path
import hashlib, json, shutil, sys
from datetime import datetime

workspace = Path(__file__).resolve().parent
stage = workspace / 'robbery-review'
target = Path(r'C:\fivem-rp\txData\Qbox_1D034C.base\resources\[lua-tracks]\[fx-scripts]\[robbery-script]\fx_robbery')
manifest = json.loads((stage / 'original-hashes.json').read_text(encoding='utf-8'))


def sha(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


# Ön doğrulama: tüm kaynak/hedef dosyalar mevcut ve hedefler incelenen sürümde
missing = [f for f in manifest if not (stage / f).is_file()]
if missing:
    sys.exit(f'Missing staged files: {missing}')
for f, expected in manifest.items():
    if not (target / f).is_file():
        sys.exit(f'Missing target file: {f}')
    if sha(target / f) != expected:
        sys.exit(f'File changed; review again: {f}')

backup = workspace / 'robbery-backups' / datetime.now().strftime('%Y%m%d-%H%M%S-%f')
backup.mkdir(parents=True, exist_ok=False)
for f in manifest:
    dest = backup / f
    dest.parent.mkdir(parents=True, exist_ok=True)
    shutil.copy2(target / f, dest)

applied = []
try:
    for f in manifest:
        applied.append(f)
        shutil.copyfile(stage / f, target / f)
        if sha(target / f) != sha(stage / f):
            raise RuntimeError(f'Verify failed: {f}')
except Exception as exc:
    print(f'ERROR: {exc}; rolling back from {backup}', file=sys.stderr)
    for f in applied:
        try:
            shutil.copyfile(backup / f, target / f)
        except Exception as rb_exc:
            print(f'ROLLBACK FAILED for {f}: {rb_exc}', file=sys.stderr)
    sys.exit(1)

for f in manifest:
    print(f'{sha(target / f)}  {f}')
print(f'Applied {len(manifest)} files; backup: {backup}')
