"""彙整執行檔內含套件的授權全文：python scripts/licenses.py 輸出檔"""
import json, pathlib, subprocess, sys

ROOT = pathlib.Path(__file__).parent.parent
NAMES = ('license', 'licence', 'copying', 'notice', 'unlicense', 'copyright')


def texts(folder: pathlib.Path):
    # 有些套件把 C 函式庫（例如 libwebp）放在子資料夾，授權檔也在裡面
    for pattern in ('*', '*/*', '*/*/*'):
        for f in sorted(folder.glob(pattern)):
            if f.is_file() and f.name.lower().startswith(NAMES) and f.suffix.lower() in ('', '.md', '.txt', '.mit', '.apache', '.bsd', '.html') and f.stat().st_size < 200_000:
                yield f.read_text('utf-8', 'replace').replace('\r\n', '\n').strip()


meta = json.loads(subprocess.run(
    ['cargo', 'metadata', '--format-version', '1', '--locked', '--filter-platform', 'x86_64-pc-windows-msvc'],
    cwd=ROOT, check=True, capture_output=True).stdout)
nodes = {n['id']: n for n in meta['resolve']['nodes']}
# 只算會連結進執行檔的套件，不含建置與測試工具
used, todo = set(), [i for i in meta['workspace_members'] if 'desktop' in i]
while todo:
    if (i := todo.pop()) in used:
        continue
    used.add(i)
    todo += [d['pkg'] for d in nodes[i]['deps'] if any(k['kind'] is None for k in d['dep_kinds'])]

items = []
for p in meta['packages']:
    if p['id'] in used and p['id'] not in meta['workspace_members']:
        items.append((p['name'], p['version'], p['license'] or '見下方全文', p['repository'] or '', pathlib.Path(p['manifest_path']).parent, p['authors']))
lock = json.loads((ROOT / 'web/package-lock.json').read_text('utf-8'))['packages']
for name in ('svelte', '@lucide/svelte', '@tauri-apps/api'):
    folder = ROOT / 'web/node_modules' / name
    p = json.loads((folder / 'package.json').read_text('utf-8'))
    repo = p.get('repository', '')
    items.append((name, lock[f'node_modules/{name}']['version'], p['license'], repo.get('url', '') if isinstance(repo, dict) else repo, folder, []))

bodies: dict[str, list[str]] = {}
out = ['素材庫使用的第三方套件', '', '套件的原始碼都可以從下列網址或 crates.io、npm 取得。', '']
bare = []
for name, version, license_, repo, folder, authors in sorted(items):
    out.append(f'{name} {version}  [{license_}]  {repo}')
    found = list(texts(folder))
    for t in found:
        bodies.setdefault(t, []).append(f'{name} {version}')
    if not found:
        bare.append(f'{name} {version}  [{license_}]  {", ".join(authors)}')
if bare:
    out += ['', '以下套件沒有隨附授權檔，依其標示的授權使用：', *bare]
for text, users in bodies.items():
    out += ['', '=' * 78, '適用於：' + '、'.join(dict.fromkeys(users)), '-' * 78, text]
pathlib.Path(sys.argv[1]).write_text('\n'.join(out) + '\n', 'utf-8')
print(f'{len(items)} 個套件，{len(bodies)} 份授權文字，{len(bare)} 個沒有隨附授權檔')
