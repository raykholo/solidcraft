#!/usr/bin/env python3
"""Stage pinned, verified browser component tooling; also usable by browser-test servers."""
import hashlib
import io
import os
from pathlib import Path
import tarfile
import urllib.request

URL = 'https://registry.npmjs.org/@bytecodealliance/jco-transpile/-/jco-transpile-0.26.0.tgz'
SHA256 = '1dc133ebc3e2edde6f038de13660827b6319c97a6799de378e695dc3847cc02b'
root = Path(__file__).resolve().parents[2]
cache = root / '.lane' / 'plugin-runtime.tgz'
if not cache.exists():
    cache.parent.mkdir(parents=True, exist_ok=True)
    data = urllib.request.urlopen(URL, timeout=120).read()
    if hashlib.sha256(data).hexdigest() != SHA256:
        raise RuntimeError('plugin runtime checksum mismatch')
    cache.write_bytes(data)
data = cache.read_bytes()
if hashlib.sha256(data).hexdigest() != SHA256:
    raise RuntimeError('cached plugin runtime checksum mismatch')
output = Path(os.environ.get('SOLIDCRAFT_PLUGIN_RUNTIME_OUT', Path(__file__).parent / 'plugin-runtime'))
output.mkdir(parents=True, exist_ok=True)
names = ['js-component-bindgen-component-instantiation.js'] + [f'js-component-bindgen-component.core{s}.wasm' for s in ['', '2', '3', '4']]
with tarfile.open(fileobj=io.BytesIO(data)) as archive:
    for name in names:
        entry = archive.extractfile('package/vendor/' + name)
        if entry is None:
            raise RuntimeError('missing runtime asset ' + name)
        (output / name).write_bytes(entry.read())
    licence = archive.extractfile('package/LICENSE')
    if licence is None:
        raise RuntimeError('missing licence')
    (output / 'LICENSE').write_bytes(licence.read())
