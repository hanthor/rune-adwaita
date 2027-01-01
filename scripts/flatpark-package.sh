#!/usr/bin/env bash
# Puts Passwords' FlatPark package together, for registry/org.tunaos.Passwords there, from the
# archives of a release. Usage: scripts/flatpark-package.sh ARCHIVES OUT [URL of the archives]
# With only one architecture's archive, as in a test, the package is for that one alone.
set -euo pipefail
cd "$(dirname "$0")/.."
archives=$(realpath "${1:?usage: $0 ARCHIVES OUT [URL]}") out=${2:?}
app=apps/tuna-passwords id=org.tunaos.Passwords
version=$(sed -n 's/^version = "\(.*\)"/\1/p' $app/Cargo.toml)
grep -q "<release version=\"$version\"" $app/data/$id.metainfo.xml ||
  { echo "$version isn't in the metainfo" >&2; exit 1; }

mkdir -p "$out/screenshots"
cp $app/flatpak/{flatpark.yml,$id.yml,apply_extra.sh,resolve-update.sh} "$out"
cp $app/data/$id.{desktop,metainfo.xml,svg} "$out"
cp $app/data/screenshots/*.png "$out/screenshots"
python3 - "$archives" "$out" "$id" "$version" "${3:-}" <<'P'
import hashlib, pathlib, re, sys
archives, out, name, version, url = sys.argv[1:]
manifest = pathlib.Path(out, f"{name}.yml")
text = manifest.read_text()
found = []
for arch in ("x86_64", "aarch64"):
    archive = pathlib.Path(archives, f"tuna-passwords-{arch}.tar.gz")
    if archive.exists():
        data = archive.read_bytes()
        found.append(arch)
        text = text.replace(f'"@SHA256_{arch}@"', hashlib.sha256(data).hexdigest())
        text = text.replace(f"@SIZE_{arch}@", str(len(data)))
    else:
        text = re.sub(rf"      - type: extra-data\n(?:        .*\n)*?          - {arch}\n(?:        .*\n)*", "", text)
text = text.replace("@VERSION@", version)
if url:
    text = re.sub(r"url: .*/", f"url: {url.rstrip('/')}/", text)
assert found and "@" not in text, text
manifest.write_text(text)
if len(found) == 1:
    descriptor = pathlib.Path(out, "flatpark.yml")
    descriptor.write_text(descriptor.read_text().replace("[x86_64, aarch64]", f"[{found[0]}]"))
P
echo "$version in $out"
