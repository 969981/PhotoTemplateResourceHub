import json,re
from pathlib import Path
root=Path(__file__).resolve().parents[1]
def read(p): return json.loads((root/p).read_text(encoding='utf-8'))
lock=read('sources/lock.json'); summary=read('indexes/inventory-summary.json'); cats={x['id'] for x in read('taxonomy/categories.json')}; total=0
for x in lock['resolved']:
    snap=read('indexes/inventory/'+x['source_id']+'.json'); assert snap['source_id']==x['source_id'] and snap['revision']==x['revision'] and snap['repository']==x['repository']; assert re.fullmatch('[a-f0-9]{40}',x['revision']); seen=set()
    for e in snap['entries']:
        assert e['source_id']==x['source_id'] and e['source_revision']==x['revision']
        k=(e['source_path'],e.get('entry_id')); assert k not in seen; seen.add(k)
        assert re.fullmatch('[a-f0-9]{40}',e['git_blob_sha']) and e['size_bytes']>=0
        assert all(c in cats for c in e['categories_candidate'])
        assert not e['redistribution_allowed'] and e['license_status']=='pending_review' and e['sha256'] is None and not e['format_validated']
        if e['format_candidate']=='lutpack_entry': assert 0<=e['pack_offset'] and 0<e['pack_length'] and e['pack_offset']+e['pack_length']<=e['size_bytes']
    report=next(y for y in summary['sources'] if y['id']==x['source_id']); assert report['count']==len(seen) and report['revision']==x['revision']; total+=len(seen)
assert total==summary['candidate_count'] and summary['approved_count']==0 and summary['actual_asset_count']==0
print(f'Validated {total} metadata-only candidates from {len(lock["resolved"])} pinned sources')
