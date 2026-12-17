"""Attach the public signature only. The OpenIDEA CLI verifies the package."""
import base64
import json
import os
from pathlib import Path
from zipfile import ZipFile

key = "qwKuLuDXROzfd1yeIVftts5J7cVO/fWHTAFWzjlvdXI="
signature = os.environ["SIGNATURE"]
assert len(base64.b64decode(signature, validate=True)) == 64
identity = dict(publisher="yuhanggit", key=key, signature=signature)
[package] = Path("package").glob("*.oiplugin")
with ZipFile(package, "a") as archive:
    assert "SIGNATURE.json" not in archive.namelist()
    for path in ("plugin.toml", "settings.schema.json", "icon.svg"):
        assert archive.read(path) == Path(path).read_bytes()
    archive.writestr("SIGNATURE.json", json.dumps(identity))
publisher = dict(id=identity["publisher"], name="YuHangGit", keys=[dict(key=key)])
Path("package/index.json").write_text(json.dumps(dict(format=1, publishers=[publisher])))

