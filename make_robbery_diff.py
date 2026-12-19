from pathlib import Path
import difflib, hashlib, json, sys

workspace = Path(__file__).resolve().parent
stage = workspace / 'robbery-review'
target = Path(r'C:\fivem-rp\txData\Qbox_1D034C.base\resources\[lua-tracks]\[fx-scripts]\[robbery-script]\fx_robbery')
manifest = json.loads((stage / 'original-hashes.json').read_text(encoding='utf-8'))


def sha(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


# Ön doğrulama: dosyalar mevcut ve hedefler incelenen (orijinal) sürümde olmalı
missing = [f for f in manifest if not (stage / f).is_file()]
if missing:
    sys.exit(f'Missing staged files: {missing}')
for f, expected in manifest.items():
    if not (target / f).is_file():
        sys.exit(f'Missing target file: {f}')
    if sha(target / f) != expected:
        sys.exit(f'Target differs from original-hashes.json (already applied or changed?): {f}')

out = []
for f in manifest:
    a = (target / f).read_text(encoding='utf-8').splitlines(True)
    b = (stage / f).read_text(encoding='utf-8').splitlines(True)
    out += difflib.unified_diff(a, b, f'a/{f}', f'b/{f}')
(stage / 'changes.diff').write_text(''.join(out), encoding='utf-8')
print(f'{len(out)} diff lines written')
