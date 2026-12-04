"""Check Slint messages and build the pre-Wasm labels from the app catalog."""
import argparse
import json
from pathlib import Path
import re

root = Path(__file__).resolve().parents[1]
literal = r'"(?:\\.|[^"\\])*"'
catalog = {}
modules = (root / 'i18n/modules.txt').read_text().splitlines()
for module in modules:
    path = root / module / 'i18n/ru.po'
    for key, value in re.findall(rf'^msgid ({literal})\nmsgstr ({literal})', path.read_text(), re.M):
        catalog[json.loads(key)] = json.loads(value)

errors = []
for directory in [module if module == 'uikit' else module + '/ui' for module in modules]:
    for path in (root / directory).rglob('*.slint'):
        if "harness" in path.parts:
            continue
        for number, line in enumerate(path.read_text().splitlines(), 1):
            for key in re.findall(rf'@tr\(\s*({literal})', line):
                if not catalog.get(json.loads(key)):
                    errors.append(f'{path}:{number}: missing Russian translation for {key}')
            bare = re.search(rf'\b(?:text|label|placeholder-text|accessible-label|title|description)\s*:\s*({literal})', line)
            if bare and re.search(r'[a-zа-я]', bare[1], re.I) and bare[1] not in ('"M"', '"ArxHub"', '"English"', '"Русский"'):
                errors.append(f'{path}:{number}: wrap {bare[1]} in @tr')
# Direct presentation setters and registry labels must use catalog IDs or computed values.
rust_literal = re.compile(
    r'(?:\bset_(?:status|activity|routine_status|title|placeholder|error|import_status|attachment_status)\s*\(\s*'
    r'|\b(?:Section::new|BlockAction::(?:new|insert))\(\s*\d+\s*,\s*)'
    rf'({literal})', re.S
)
for module in modules:
    for path in (root / module / 'src').rglob('*.rs'):
        if 'tests' in path.stem:
            continue
        source = re.split(r'#\[cfg\([^\]]*\btest\b[^\]]*\)\]\s*mod ', path.read_text())[0]
        for match in rust_literal.finditer(source):
            if re.search(r'[a-zа-я]', match[1], re.I):
                number = source.count('\n', 0, match.start()) + 1
                errors.append(f'{path}:{number}: localize UI literal {match[1]}')
if errors:
    raise SystemExit('\n'.join(errors))

args = argparse.ArgumentParser()
args.add_argument('--web', type=Path)
output = args.parse_args().web
if output:
    html = (root / 'app/web/index.html').read_text()
    keys = [json.loads(k) for k in re.findall(rf'messageFor\(({literal})\)', html)]
    messages = json.dumps({key: catalog[key] for key in keys}, ensure_ascii=False)
    output.write_text(html.replace('/* bundled translations */ {}', messages))
