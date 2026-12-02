import json
from pathlib import Path
from jsonschema import Draft202012Validator, FormatChecker
ROOT = Path(__file__).resolve().parents[1]
def load(p): return json.loads((ROOT / p).read_text(encoding="utf-8"))
def validate(data, schema): Draft202012Validator(load(schema), format_checker=FormatChecker()).validate(data)
def unique(rows):
    result = {x["id"]: x for x in rows}
    assert len(result) == len(rows), "duplicate IDs"
    return result
c = load("taxonomy/categories.json"); t = load("taxonomy/tags.json"); s = load("sources/registry.json"); templates = load("indexes/templates.json")
for rows, schema in [(c,"categories"),(t,"tags"),(s,"sources")]: validate(rows, f"schemas/{schema}.schema.json")
ci, ti, si = map(unique,(c,t,s)); unique(templates)
assert sum(x["parent"] is None for x in c) == 12
assert len(c) - 12 >= 100 and len(t) >= 200 and len(s) >= 8
for x in c:
    if x["parent"] is not None: assert x["parent"] in ci and ci[x["parent"]]["parent"] is None and x["id"].startswith(x["parent"] + ".")
for x in t: assert x["id"].startswith(x["dimension"] + ".")
for target in load("taxonomy/aliases.json").values(): assert target in ci
for source in s:
    if source["license_status"] != "verified": assert not source["redistribution_allowed"]
for x in templates:
    validate(x,"schemas/template.schema.json"); unique(x["variants"])
    assert x["primary_category"] in x["categories"] and all(i in ci for i in x["categories"])
    assert all(i in ti for i in x["tags"])
    for v in x["variants"]:
        assert v["source_id"] in si
        if v["redistribution_allowed"]:
            assert v["license_status"] == "verified" and all(v[k] for k in ["license_spdx","license_evidence","source_revision","source_path","path","sha256"])
        else: assert v["path"] is None, "unapproved assets must remain metadata-only"
print(f"Validated {len(c)} categories, {len(t)} tags, {len(s)} sources, {len(templates)} templates")
