"""Writes the evidence record test vectors, their manifest and the
powers-of-two number table.

This is the second implementation of the canonical encoding: it shares no
code with the Rust crate. The vectors themselves are in cases_base.py and
cases_later.py, which add them to the lists in registry.py. To regenerate
and compare, from the repository root:

    python3 -B spec/evidence/generator/gen.py spec/evidence/vectors
    git diff --exit-code spec/evidence/vectors

then run the crate's tests, which read every file this writes. It needs
only the Python standard library.
"""

import json
import os
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

from canon import digest, es_number  # noqa: E402
from registry import RULES, invalid, valid  # noqa: E402
import cases_base  # noqa: E402,F401
import cases_later  # noqa: E402,F401


# ---------------------------------------------------------------- write
def main(out):
    for sub_dir in ("valid", "invalid"):
        os.makedirs(os.path.join(out, sub_dir), exist_ok=True)
        for f in os.listdir(os.path.join(out, sub_dir)):
            os.remove(os.path.join(out, sub_dir, f))
    entries = []
    names = set()
    for name, data, description in valid:
        path = "valid/%s.json" % name
        assert path not in names, path
        names.add(path)
        assert data.endswith(b"}") and b"\n" not in data
        open(os.path.join(out, path), "wb").write(data)
        entries.append({"file": path, "valid": True, "digest": digest(data), "description": description})
    for name, rule, data, description, also in invalid:
        path = "invalid/%02d-%s.json" % (rule, name)
        assert path not in names, path
        names.add(path)
        open(os.path.join(out, path), "wb").write(data)
        entry = {"file": path, "valid": False, "rule": rule, "rule_name": RULES[rule - 1]}
        if also:
            entry["also_breaks"] = also
        entry["description"] = description
        entries.append(entry)
    manifest = {
        "about": "Test vectors for the evidence record, written by spec/evidence/generator/gen.py. Each valid vector is its own canonical form. Each invalid vector must be rejected; `rule` is the rule a reader reports when it checks in the order section 12 gives, and `also_breaks` lists any other rule the vector breaks. Rule 1 (too_large) has no file: test it with any input over 1048576 bytes.",
        "format": "obm-evidence/1.0",
        "reader_minor": 0,
        "vectors": entries,
    }
    text = json.dumps(manifest, indent=2, ensure_ascii=False) + "\n"
    # Bytes, so that no platform turns the newlines into CRLF.
    open(os.path.join(out, "manifest.json"), "wb").write(text.encode("utf-8"))
    powers = [[e, es_number(2.0 ** e)] for e in range(-1074, 1024)]
    table = {
        "about": "The canonical text of every positive power of two, 2^-1074 to 2^1023, as [exponent, text]. Written by spec/evidence/generator/gen.py from Python's shortest round-trip digits.",
        "values": powers,
    }
    lines = ",\n".join("    " + json.dumps(row) for row in powers)
    header = json.dumps({"about": table["about"]}, ensure_ascii=False)[:-1]
    text = header + ',\n  "values": [\n' + lines + "\n  ]\n}\n"
    assert json.loads(text) == table
    open(os.path.join(out, "powers-of-two.json"), "wb").write(text.encode("utf-8"))
    print(len(valid), "valid,", len(invalid), "invalid,", len(powers), "powers of two")


main(sys.argv[1])
