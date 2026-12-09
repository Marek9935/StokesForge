"""Makes the .pptx of the #579 trial from objects written by ole_object::write (#610)."""
import sys, pathlib, zipfile, hashlib, json
here = pathlib.Path(__file__).resolve().parent
sys.path.insert(0, str(here.parent / "558-etude" / "ole"))
sys.argv = [sys.argv[0], str(here / "fichiers")]
import build
out = {}
for tag, name in (("obj-petit", "1-objet-petit"), ("obj-gros", "2-objet-gros")):
    data = (here / "fichiers" / f"{tag}.bin").read_bytes()
    build.ole_bin = lambda n, d=data: d
    path = here / "fichiers" / f"{name}.pptx"
    build.pptx(path, 0)
    back = zipfile.ZipFile(path).read("ppt/embeddings/oleObject1.bin")
    assert back == data
    out[path.name] = {"pptx": path.stat().st_size, "bin": len(data), "sha256": hashlib.sha256(data).hexdigest()}
(here / "fichiers" / "attendu.json").write_text(json.dumps(out, indent=1)); print(json.dumps(out, indent=1))
