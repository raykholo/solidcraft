#!/usr/bin/env python3
"""Check all three saved designs using CLI eval reports (eval also refuses failed features)."""
import json
from pathlib import Path
for size in (140, 100, 180):
    data = json.loads(Path(f'eval-{size}.json').read_text())
    assert data['body_count'] == 1, (size, data)
    assert data['total']['volume_mm3'] > 0, (size, data)
    timeline = data['timeline']
    assert timeline, (size, 'missing editable history')
    for feature in timeline:
        assert not feature.get('error'), (size, feature)
        assert feature.get('status', '').lower() not in ('failed', 'error'), (size, feature)
    print(f'{size} mm: one body, editable history, no failed feature')
