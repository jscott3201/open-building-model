"""Writes the evidence record test vectors, their manifest and the
powers-of-two number table.

This is the second implementation of the canonical encoding: it shares no
code with the Rust crate. To regenerate and compare, from the repository
root:

    python3 -B spec/evidence/generator/gen.py spec/evidence/vectors
    git diff --exit-code spec/evidence/vectors

then run the crate's tests, which read every file this writes. It needs
only the Python standard library.
"""

import copy
import json
import os
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

from canon import canonical, digest, es_number  # noqa: E402
from records import (  # noqa: E402
    ANALOG, BINARY, COIL, DELETE, LATER, MINIMAL, MODBUS, MULTISTATE, PRESENCE, BS,
    fail, nof, off, stats_of, with_changes, withheld,
)

RULES = [
    "too_large", "invalid_utf8", "syntax", "whitespace", "duplicate_key", "key_order",
    "escape", "number_form", "non_finite", "forbidden_character", "limits", "key_name",
    "format", "unsupported_version", "missing_field", "wrong_type", "unknown_field",
    "unknown_value", "point_id", "timestamp", "out_of_range", "text_too_long", "raw_text",
    "identifier", "reading_shape", "time_order", "modbus_layout", "stats", "histogram",
    "empty_object",
]

valid = []
invalid = []


def ok(name, record, description):
    valid.append((name, canonical(record), description))


def bad(name, rule, data, description, also=()):
    """An invalid vector. `rule` is the rule a reader reports under the
    order of checks in section 12; `also` lists other rules it breaks."""
    if isinstance(data, dict):
        data = canonical(data)
    invalid.append((name, RULES.index(rule) + 1, data, description,
                    [RULES.index(a) + 1 for a in also]))


def sub(base_bytes, old, new, count=1):
    assert base_bytes.count(old) >= 1, old
    return base_bytes.replace(old, new, count)


# ---------------------------------------------------------------- valid
ok("minimal", MINIMAL, "The smallest valid record: a BACnet object with only the required fields.")
ok("bacnet-analog", ANALOG,
   "A routed BACnet analog input with device facts, BACnet REAL values widened to binary64, and statistics with status flags.")
ok("bacnet-binary", BINARY, "A BACnet binary value with a priority array, state texts and a two-state histogram.")
ok("bacnet-multistate", MULTISTATE,
   "A BACnet multistate value with state text, an offered empty description and a histogram with a gap.")
ok("modbus-register", MODBUS,
   "A Modbus holding register pair declared by a register map, with scale, word and byte order, device identification, and statistics over the raw values.")
ok("modbus-coil", COIL, "A Modbus coil: one bool, no word or byte order, a map with only its digest.")
ok("presence", PRESENCE,
   "Not asked (absent), offered empty, not offered, and every failure reason; statistics with no samples.")

long_name = "N" * 1024
long_desc = "é" * 2048
ok("max-lengths", with_changes(with_changes(with_changes(with_changes(MINIMAL,
   ["properties"], {
       "object_name": off(long_name),
       "description": off(long_desc),
       "units_text": off("µ" * 128),
       "state_text": off(["S%d" % i for i in range(255)] + ["x" * 256]),
   }), ["source", "mac"], "ab" * 18), ["point_id"], "pt_7zzzzzzzzzzzzzzzzzzzzzzzzz"),
   ["last_seen"], "9999-12-31T23:59:59.999Z"),
   "Every bound reached exactly: a 1024-byte name, a 4096-byte description of two-byte characters, 256-byte unit text, 256 state texts, an 18-byte MAC.")

hostile = with_changes(MINIMAL, ["properties"], {
    "object_name": off("<script>alert('x')</script>"),
    "description": off("'; DROP TABLE points; -- $(rm -rf /) `id` {{7*7}} ${jndi:x} %s%n ../../etc/passwd"
                       + chr(0x202E) + "evil" + chr(0x202C) + "\tTab\nLine 2\r\n" + '"quoted" ' + BS + " backslash"),
    "device_type": off("温度センサー 🌡️ Température Ä Å é ﬁ טמפ"),
    "profile_name": off({"charset": 0, "hex": "1b5b324a414855" }),
    "units_text": off({"charset": 5, "hex": "b043854b"}),
    "active_text": off({"charset": 1, "hex": "8140"}),
    "inactive_text": off({"charset": 0, "hex": "ff4f6666"}),
})
ok("hostile-text", hostile,
   "Text that looks like markup, SQL, shell, templates and paths; non-ASCII scripts and emoji; a bidirectional override; tab and newlines; and raw-form text holding an escape sequence, a C1 control, a double-byte character set and invalid UTF-8.")

numbers = with_changes(MINIMAL, ["properties"], {
    "min_present_value": off(-1e21),
    "max_present_value": off(1.7976931348623157e308),
    "cov_increment": off(1e-7),
    "relinquish_default": off(0.000001),
})
numbers = with_changes(numbers, ["stats"], {
    "window_start": "2026-11-02T09:15:00.000Z", "window_end": "2026-11-02T09:15:00.000Z",
    "count": 9007199254740991, "failed": 0, "non_numeric": 9007199254740990,
    "first": "2026-11-02T09:15:00.000Z", "last": "2026-11-02T09:15:00.000Z",
    "changes": 1, "min": 5e-324, "max": 5e-324, "mean": 5e-324, "distinct": 1,
})
ok("numbers", numbers,
   "Number forms at the edges: exponents, the largest and smallest binary64 values, and the largest count.")

ok("numbers-powers-of-two", with_changes(MINIMAL, ["properties"], {
    "cov_increment": off(2.0 ** -24),
    "max_present_value": off(2.0 ** 89),
    "min_present_value": off(2.0 ** -25),
    "relinquish_default": off(2.0 ** -44),
}), "Powers of two where the nearest decimal does not read back (2^-24, 2^-44, 2^89) and an exact 17-digit tie that goes to the even digit (2^-25).")

undeclared_with_stats = with_changes(with_changes(with_changes(MODBUS, ["source", "word_order"], DELETE),
                                                  ["source", "byte_order"], DELETE),
                                     ["point_id"], "pt_01jd3x4q8v2n6m5r7t9w0y1z2h")
undeclared = with_changes(undeclared_with_stats, ["stats"], DELETE)
ok("modbus-undeclared-order", undeclared,
   "A two-register Modbus value whose map declares no word or byte order: both are absent, not guessed, and so are the statistics, since decoding a value of two registers needs a word order.")

ok("all-non-numeric", with_changes(MINIMAL, ["stats"], {
    "window_start": "2026-11-02T09:15:00.000Z", "window_end": "2026-11-02T09:15:00.000Z",
    "count": 3, "failed": 0, "non_numeric": 3, "changes": 0,
    "first": "2026-11-02T09:15:00.000Z", "last": "2026-11-02T09:15:00.000Z"}),
   "Statistics whose samples were all non-numeric: no min, max, mean or distinct.")

future = copy.deepcopy(MINIMAL)
future["format"] = LATER
future["scan_note"] = {"nested": [1, "two", None, True, {"deep": 0.5}]}
future["source"]["port_kind"] = "ip"
future["properties"] = {"object_name": off("AHU-1 SAT"), "units_alias": nof("source"),
                        "description": {"status": "failed", "reason": "busy", "retry_after": 30},
                        "profile_name": off({"charset": 0, "hex": "1b", "lang": "en"}),
                        "state_text": off(["Auto", {"charset": 0, "hex": "1b41", "note": "x"}])}
ok("unknown-fields-later-minor", future,
   "A record of minor version 1.999 with fields, raw-form members and an open-set value this reader does not know: they are preserved.")

later_kind = copy.deepcopy(MINIMAL)
later_kind["format"] = LATER
later_kind["source"] = {"kind": "fieldbus_gateway", "station": "Station-A", "path": "points/point-7"}
ok("unknown-kind-later-minor", later_kind,
   "A source kind of a later minor version: preserved as an opaque source.")

ext = copy.deepcopy(MINIMAL)
ext["source"] = {"kind": "x-cloud-feed", "feed": "feed-17", "tag": ["a", "b"]}
ext["properties"] = {"object_name": off("Zone 4 temp"), "units_text": off("°C"),
                     "description": fail("error", **{"class": 2, "code": 32})}
ok("extension-kind", ext, "An extension source kind in a 1.0 record: its members are kept and given no meaning.")

# ---------------------------------------------------------------- invalid
m = canonical(MINIMAL)

bad("invalid-utf8", "invalid_utf8", sub(m, b'"bacnet"', b'"bac\xffnet"'), "A byte that is not UTF-8 inside a string.")
bad("byte-order-mark", "invalid_utf8", b"\xef\xbb\xbf" + m, "A UTF-8 byte order mark before the record.")

bad("truncated", "syntax", m[:-1], "The closing brace is missing.")
bad("nan-literal", "syntax", sub(m, b'"object_instance":3', b'"object_instance":NaN'), "NaN written as a bare word.")
bad("leading-zero", "syntax", sub(m, b'"object_instance":3', b'"object_instance":03'), "A number with a leading zero.")
bad("top-level-array", "syntax", b"[" + m + b"]", "An array holding the record instead of the record itself.")

bad("trailing-newline", "whitespace", m + b"\n", "A line feed after the record.")
bad("pretty-printed", "whitespace", json.dumps(json.loads(m), indent=2, sort_keys=True).encode(),
    "The record laid out with indentation.")
bad("space-after-colon", "whitespace", sub(m, b'"kind":"bacnet"', b'"kind": "bacnet"'), "One space after a colon.")

bad("duplicate-key", "duplicate_key", sub(m, b'"kind":"bacnet"', b'"kind":"bacnet","kind":"bacnet"'),
    "The source kind written twice, in a row.")
bad("key-order", "key_order", sub(m, b'"object_instance":3,"object_type":0', b'"object_type":0,"object_instance":3'),
    "Two members of the source swapped.")
bad("schema-order", "key_order",
    b'{"format":"obm-evidence/1.0","point_id":"pt_01jd3x4q8v2n6m5r7t9w0y1z2a","source":{"device_instance":1201,"kind":"bacnet","mac":"c0000202bac0","object_instance":3,"object_type":0},"first_seen":"2026-11-02T09:15:00.000Z","last_seen":"2026-11-02T09:15:00.000Z"}',
    "Top-level fields in the order the tables list them, not sorted.")

named = canonical(with_changes(MINIMAL, ["properties"], {"object_name": off("AHU/1")}))
bad("escape-unicode", "escape", sub(named, b"AHU/1", b"AHU" + (BS + "u002f").encode() + b"1"),
    "A character written as a backslash-u escape.")
bad("escape-solidus", "escape", sub(named, b"AHU/1", b"AHU" + (BS + "/").encode() + b"1"),
    "A solidus written with an escape.")

bad("number-trailing-zero", "number_form", sub(m, b'"object_instance":3', b'"object_instance":3.0'), "3 written as 3.0.")
bad("number-exponent", "number_form", sub(m, b'"device_instance":1201', b'"device_instance":1.201e3'),
    "1201 written with an exponent.")
cov = canonical(with_changes(MINIMAL, ["properties"], {"cov_increment": off(0.5)}))
bad("negative-zero", "number_form", sub(cov, b'"value":0.5', b'"value":-0'), "Negative zero written as -0.")
bad("number-upper-e", "number_form", sub(cov, b'"value":0.5', b'"value":1E-7'), "An upper-case exponent marker.")

bad("non-finite", "non_finite", sub(cov, b'"value":0.5', b'"value":1e400'), "A number too large for binary64.")

bad("c1-control", "forbidden_character", sub(named, b"AHU/1", "AHU\u0085".encode()), "A C1 control (NEL) written raw.")
bad("raw-escape-character", "forbidden_character", sub(named, b"AHU/1", b"AHU\x1b[2J"),
    "An ESC control character written raw in a name.")
bad("raw-tab", "forbidden_character", sub(named, b"AHU/1", b"AHU\t1"), "A tab written raw instead of escaped.")
bad("delete-character", "forbidden_character", sub(named, b"AHU/1", b"AHU\x7f"), "U+007F in a name.")

deep = copy.deepcopy(future)
deep["scan_note"] = {"a": {"b": {"c": {"d": {"e": {"f": {"g": {"h": 1}}}}}}}}
bad("too-deep", "limits", deep, "A preserved field nested nine levels deep.")
long_extra = copy.deepcopy(future)
long_extra["scan_note"] = "z" * 8193
bad("string-too-long", "limits", long_extra, "A preserved string of 8193 bytes.")
bad("too-many-items", "limits", with_changes(MINIMAL, ["properties"], {"state_text": off(["s"] * 257)}),
    "A state text list of 257 items.")

upper_key = canonical(future)
bad("key-name", "key_name", sub(upper_key, b'"scan_note"', b'"scan-note"'),
    "A key with a hyphen, in a 1.999 record.")

bad("format-missing", "format", with_changes(MINIMAL, ["format"], DELETE), "No format field.")
bad("format-malformed", "format", with_changes(MINIMAL, ["format"], "obm-evidence/1"), "A format with no minor version.")
bad("format-not-string", "format", with_changes(MINIMAL, ["format"], 1), "A format that is a number.")

bad("version-2", "unsupported_version", with_changes(MINIMAL, ["format"], "obm-evidence/2.0"), "Major version 2.")
bad("version-0", "unsupported_version", with_changes(MINIMAL, ["format"], "obm-evidence/0.9"), "Major version 0.")

bad("missing-point-id", "missing_field", with_changes(MINIMAL, ["point_id"], DELETE), "No point_id.")
bad("missing-mac", "missing_field", with_changes(MINIMAL, ["source", "mac"], DELETE), "A BACnet source with no MAC.")
bad("missing-window", "missing_field", with_changes(PRESENCE, ["stats", "window_start"], DELETE),
    "Statistics with no window start.")

bad("instance-as-string", "wrong_type", with_changes(MINIMAL, ["source", "device_instance"], "1201"),
    "A device instance written as a string.")
bad("name-as-number", "wrong_type", with_changes(MINIMAL, ["properties"], {"object_name": off(42)}),
    "An object name that is a number.")

bad("unknown-field", "unknown_field", with_changes(MINIMAL, ["scan_note"], "x"),
    "A field this version does not define, in a 1.0 record.")
bad("misspelled-field", "unknown_field", with_changes(MINIMAL, ["properties"], {"descripton": off("x")}),
    "A misspelled property name in a 1.0 record.")

bad("unknown-kind", "unknown_value", with_changes(MINIMAL, ["source"], {"kind": "fieldbus_gateway", "station": "A"}),
    "A source kind 1.0 does not define, in a 1.0 record.")
bad("unknown-status", "unknown_value", with_changes(MINIMAL, ["properties"], {"object_name": {"status": "maybe"}}),
    "A reading status outside the closed set.")
bad("unknown-reason", "unknown_value", with_changes(MINIMAL, ["properties"], {"object_name": fail("busy")}),
    "A failure reason 1.0 does not define, in a 1.0 record.")
bad("unknown-register-kind", "unknown_value", with_changes(COIL, ["source", "register_kind"], "coils"),
    "A register kind outside the closed set.")
bad("bad-extension-kind", "unknown_value", with_changes(MINIMAL, ["source"], {"kind": "x-"}),
    "An extension kind with nothing after the prefix.")

for name, pid, what in [
    ("point-id-upper-case-body", "pt_01JD3X4Q8V2N6M5R7T9W0Y1Z2A", "A point id whose ULID is in upper case."),
    ("point-id-no-prefix", "01jd3x4q8v2n6m5r7t9w0y1z2a", "A lower-case ULID without the pt_ prefix."),
    ("point-id-bare-ulid", "01JD3X4Q8V2N6M5R7T9W0Y1Z2A", "A bare upper-case ULID, the form an earlier draft used."),
    ("point-id-wrong-prefix", "pi_01jd3x4q8v2n6m5r7t9w0y1z2a", "A point id with the prefix pi_."),
    ("point-id-upper-case-prefix", "PT_01jd3x4q8v2n6m5r7t9w0y1z2a", "A point id with the prefix in upper case."),
    ("point-id-letter-i", "pt_01jd3x4q8v2n6m5r7t9w0y1z2i", "A point id with the letter i, which Crockford base 32 leaves out."),
    ("point-id-letter-l", "pt_01jd3x4q8v2n6m5r7t9w0y1z2l", "A point id with the letter l, which Crockford base 32 leaves out."),
    ("point-id-letter-o", "pt_01jd3x4q8v2n6m5r7t9w0y1z2o", "A point id with the letter o, which Crockford base 32 leaves out."),
    ("point-id-letter-u", "pt_01jd3x4q8v2n6m5r7t9w0y1z2u", "A point id with the letter u, which Crockford base 32 leaves out."),
    ("point-id-overflow", "pt_81jd3x4q8v2n6m5r7t9w0y1z2a", "A point id whose first ULID character is above 7, more than 128 bits."),
    ("point-id-short", "pt_01jd3x4q8v2n6m5r7t9w0y1z2", "A point id with 25 ULID characters."),
    ("point-id-long", "pt_01jd3x4q8v2n6m5r7t9w0y1z2ab", "A point id with 27 ULID characters."),
]:
    bad(name, "point_id", with_changes(MINIMAL, ["point_id"], pid), what)

for name, ts, what in [
    ("timestamp-no-such-day", "2026-02-29T09:15:00.000Z", "29 February in a year that is not a leap year."),
    ("timestamp-offset", "2026-11-02T09:15:00.000+01:00", "A time with an offset instead of Z."),
    ("timestamp-no-millis", "2026-11-02T09:15:00Z", "A time without milliseconds."),
    ("timestamp-leap-second", "2026-11-02T09:14:60.000Z", "Second 60."),
]:
    bad(name, "timestamp", with_changes(MINIMAL, ["first_seen"], ts), what)

for name, path, value, what in [
    ("device-instance-wildcard", ["source", "device_instance"], 4194303, "The wildcard device instance."),
    ("object-type-too-large", ["source", "object_type"], 1024, "Object type 1024."),
    ("object-instance-negative", ["source", "object_instance"], -1, "A negative object instance."),
    ("object-instance-fraction", ["source", "object_instance"], 3.5, "An object instance of 3.5."),
    ("network-zero", ["source", "network"], 0, "Network number 0."),
    ("network-broadcast", ["source", "network"], 65535, "Network number 65535."),
]:
    bad(name, "out_of_range", with_changes(MINIMAL, path, value), what)
bad("unit-id-too-large", "out_of_range", with_changes(COIL, ["source", "unit_id"], 256), "Unit id 256.")
bad("count-too-large", "out_of_range", with_changes(PRESENCE, ["stats", "failed"], 9007199254740992),
    "A count of 2^53.")

bad("name-too-long", "text_too_long", with_changes(MINIMAL, ["properties"], {"object_name": off("N" * 1025)}),
    "An object name of 1025 bytes.")
bad("description-too-long", "text_too_long",
    with_changes(MINIMAL, ["properties"], {"description": off("é" * 2048 + "a")}),
    "A description of 4097 bytes, 2049 characters.")
bad("raw-too-long", "text_too_long",
    with_changes(MINIMAL, ["properties"], {"units_text": off({"charset": 1, "hex": "81" * 257})}),
    "A raw-form unit text of 257 bytes.")

bad("raw-not-needed", "raw_text",
    with_changes(MINIMAL, ["properties"], {"object_name": off({"charset": 0, "hex": "414855"})}),
    "Plain ASCII in raw form.")
bad("raw-latin1-not-needed", "raw_text",
    with_changes(MINIMAL, ["properties"], {"object_name": off({"charset": 5, "hex": "436166e9"})}),
    "ISO 8859-1 text that decodes cleanly, in raw form.")
bad("raw-upper-hex", "raw_text",
    with_changes(MINIMAL, ["properties"], {"object_name": off({"charset": 0, "hex": "1B5B"})}),
    "Raw-form hex in upper case.")

bad("mac-upper-case", "identifier", with_changes(MINIMAL, ["source", "mac"], "C0000202BAC0"), "A MAC in upper-case hex.")
bad("mac-too-long", "identifier", with_changes(MINIMAL, ["source", "mac"], "ab" * 19), "A MAC of 19 bytes.")
bad("mac-empty", "identifier", with_changes(MINIMAL, ["source", "mac"], ""), "An empty MAC.")
bad("map-digest-short", "identifier", with_changes(COIL, ["source", "map", "sha256"], "0f" * 31), "A map digest of 31 bytes.")
bad("endpoint-space", "identifier", with_changes(COIL, ["source", "endpoint"], "gateway 2:502"), "An endpoint with a space.")

for name, reading, what in [
    ("offered-without-value", {"status": "offered"}, "An offered reading with no value."),
    ("not-offered-with-value", {"status": "not_offered", "basis": "property_list", "value": "x"},
     "A not-offered reading that carries a value."),
    ("bacnet-error-without-class", fail("error", code=27), "A BACnet error without its error class."),
    ("unknown-property-as-failure", fail("error", **{"class": 2, "code": 32}),
     "unknown-property recorded as a failure instead of as not offered."),
    ("class-with-timeout", fail("timeout", **{"class": 2}), "An error class on a timeout."),
]:
    bad(name, "reading_shape", with_changes(MINIMAL, ["properties"], {"object_name": reading}), what)
bad("modbus-error-with-class", "reading_shape",
    with_changes(COIL, ["properties", "object_name"], fail("error", **{"class": 1, "code": 2})),
    "A Modbus exception given a BACnet error class.")

bad("last-before-first", "time_order", with_changes(MINIMAL, ["last_seen"], "2026-11-02T09:14:59.999Z"),
    "last_seen before first_seen.")
bad("window-reversed", "time_order", with_changes(PRESENCE, ["stats", "window_end"], "2026-11-02T09:14:00.000Z"),
    "A window that ends before it starts.")
bad("sample-outside-window", "time_order", with_changes(ANALOG, ["stats", "last"], "2026-11-02T10:31:00.000Z"),
    "A last sample after the window ends.")
early = with_changes(ANALOG, ["first_seen"], "2026-11-02T10:05:00.000Z")
bad("sample-before-first-seen", "time_order", early, "A sample earlier than first_seen.")

bad("float32-one-register", "modbus_layout",
    with_changes(with_changes(MODBUS, ["source", "data_type"], "float32"), ["source", "count"], 1),
    "A float32 that spans one register.")
bad("word-order-one-register", "modbus_layout",
    with_changes(with_changes(MODBUS, ["source", "data_type"], "uint16"), ["source", "count"], 1),
    "A word order on a one-register value.")
bad("coil-with-byte-order", "modbus_layout", with_changes(COIL, ["source", "byte_order"], "high_first"),
    "A coil with a byte order.")
bad("register-bool", "modbus_layout",
    with_changes(with_changes(with_changes(MODBUS, ["source", "data_type"], "bool"), ["source", "count"], 1),
                 ["source", "word_order"], DELETE),
    "A holding register declared bool.")

bad("non-numeric-over-count", "stats", with_changes(ANALOG, ["stats", "non_numeric"], 31), "More non-numeric samples than samples.")
bad("first-without-samples", "stats", with_changes(PRESENCE, ["stats", "first"], "2026-11-02T09:15:00.000Z"),
    "A first-sample time with no samples.")
bad("min-over-max", "stats", with_changes(ANALOG, ["stats", "min"], 15.0), "min greater than max.")
bad("changes-too-many", "stats", with_changes(ANALOG, ["stats", "changes"], 30), "As many changes as samples.")
bad("missing-mean", "stats", with_changes(ANALOG, ["stats", "mean"], DELETE), "Numeric samples with no mean.")
bad("flag-over-count", "stats", with_changes(ANALOG, ["stats", "flagged", "fault"], 31), "More faulted samples than samples.")

bad("histogram-unsorted", "histogram",
    with_changes(BINARY, ["stats", "histogram"], [{"state": 1, "count": 40}, {"state": 0, "count": 20}]),
    "Histogram states out of order.")
bad("histogram-sum", "histogram",
    with_changes(BINARY, ["stats", "histogram"], [{"state": 0, "count": 20}, {"state": 1, "count": 39}]),
    "Histogram counts that do not add up to the samples.")
bad("histogram-zero-count", "histogram",
    with_changes(with_changes(BINARY, ["stats", "histogram"],
                              [{"state": 0, "count": 20}, {"state": 1, "count": 40}, {"state": 2, "count": 0}]),
                 ["stats", "distinct"], 3),
    "A histogram entry with a count of 0.")
bad("histogram-min", "histogram", with_changes(MULTISTATE, ["stats", "min"], 0), "A histogram whose first state is not min.")


# Readings and raw forms that do not fit the source kind.
bad("basis-wrong-kind", "reading_shape", with_changes(MINIMAL, ["properties"], {"object_name": nof("register_map")}),
    "A BACnet reading not offered on the basis of a register map.")
bad("source-basis-on-bacnet", "reading_shape", with_changes(MINIMAL, ["properties"], {"object_name": nof("source")}),
    "A BACnet reading with the basis kept for other source kinds.")
bad("reject-on-modbus", "reading_shape", with_changes(COIL, ["properties", "object_name"], fail("reject", code=1)),
    "A BACnet reject recorded for a Modbus point.")
later_failure = with_changes(future, ["properties", "object_name"], fail("busy", **{"class": 2, "code": 32}))
bad("unknown-property-unrecognised-reason", "reading_shape", later_failure,
    "unknown-property recorded as a failure under a reason of a later minor version.")
bad("raw-bacnet-without-charset", "raw_text",
    with_changes(MINIMAL, ["properties"], {"object_name": off({"hex": "1b41"})}),
    "A BACnet raw-form text with no character set.")
bad("raw-modbus-with-charset", "raw_text",
    with_changes(COIL, ["properties", "object_name"], off({"charset": 0, "hex": "1b41"})),
    "A Modbus raw-form text with a character set.")

# Empty objects.
bad("empty-properties", "empty_object", with_changes(MINIMAL, ["properties"], {}), "An empty properties object.")
bad("empty-device", "empty_object", with_changes(MINIMAL, ["source", "device"], {}), "An empty BACnet device block.")
bad("empty-modbus-device", "empty_object", with_changes(COIL, ["source", "device"], {}), "An empty Modbus device block.")

# Statistics added in this version of the rules.
bad("binary-without-histogram", "histogram", with_changes(BINARY, ["stats", "histogram"], DELETE),
    "A sampled binary value with no histogram.")
flat = copy.deepcopy(ANALOG)
flat["stats"].update({"min": 13, "max": 13, "mean": 13, "distinct": 1, "changes": 0,
                      "histogram": [{"state": 13, "count": 30}]})
bad("analog-with-histogram", "histogram", flat, "A histogram on an analog point.")
bad("mean-outside-range", "stats", with_changes(ANALOG, ["stats", "mean"], 14.5), "A mean above max.")
bad("changes-too-few", "stats", with_changes(ANALOG, ["stats", "changes"], 5), "Eleven distinct values reached with five changes.")
mixed = with_changes(with_changes(MINIMAL, ["stats"], {
    "window_start": "2026-11-02T09:15:00.000Z", "window_end": "2026-11-02T09:15:00.000Z",
    "count": 4, "failed": 0, "non_numeric": 2, "changes": 0,
    "first": "2026-11-02T09:15:00.000Z", "last": "2026-11-02T09:15:00.000Z",
    "min": 1, "max": 1, "mean": 1, "distinct": 1}), ["point_id"], "pt_01jd3x4q8v2n6m5r7t9w0y1z2j")
bad("mixed-without-change", "stats", mixed, "Numeric and non-numeric samples with no change between them.")

# Numbers that read as another value.
bad("rounds-to-max", "number_form", sub(cov, b'"value":0.5', b'"value":1.7976931348623158e+308'),
    "Text that reads as the largest binary64 value but is not its canonical text.")
bad("rounds-to-infinity", "non_finite", sub(cov, b'"value":0.5', b'"value":1.7976931348623159e+308'),
    "Text just above the largest binary64 value, which reads as infinity.")
bad("rounds-to-zero", "number_form", sub(cov, b'"value":0.5', b'"value":1e-400'),
    "Text that reads as zero.")

# Inputs that break more than one rule: the reported rule is the one the
# order of checks in section 12 reaches first.
bad("reading-without-status", "missing_field",
    with_changes(MINIMAL, ["properties"], {"object_name": {"value": "x"}}), "A reading with no status.")
bad("raw-without-hex", "missing_field",
    with_changes(MINIMAL, ["properties"], {"object_name": off({"charset": 0})}), "A raw-form text with no hex.")
bad("backslash-x", "syntax", sub(named, b"AHU/1", b"AHU" + (BS + "x41").encode()),
    "A backslash-x escape, which JSON does not have.")
bad("point-id-number", "wrong_type", with_changes(MINIMAL, ["point_id"], 1), "A point id that is a number.",
    also=["point_id"])
bad("text-over-string-limit", "limits", with_changes(MINIMAL, ["properties"], {"object_name": off("N" * 8193)}),
    "An object name over the 8192-byte string limit.", also=["text_too_long"])
bad("raw-over-bound-decodable", "text_too_long",
    with_changes(MINIMAL, ["properties"], {"object_name": off({"charset": 0, "hex": "41" * 1025})}),
    "A raw-form name of 1025 bytes that would decode as plain text.", also=["raw_text"])
misspelled = copy.deepcopy(MINIMAL)
misspelled["point_ide"] = misspelled.pop("point_id")
bad("misspelled-required-field", "missing_field", misspelled,
    "point_id misspelled: the required field is missing and an unknown one is present.", also=["unknown_field"])
no_numeric = copy.deepcopy(BINARY)
for key in ("min", "max", "mean", "distinct"):
    del no_numeric["stats"][key]
no_numeric["stats"]["non_numeric"] = 60
bad("histogram-without-numeric-samples", "histogram", no_numeric, "A histogram when no sample was numeric.")

# Discrete points and their histograms.
fractional = with_changes(with_changes(BINARY, ["stats", "count"], 61), ["stats", "non_numeric"], 1)
ok("binary-fractional-sample", fractional,
   "A binary value with one sample read as a REAL 0.5: on a discrete point it counts as non-numeric.")
negative = copy.deepcopy(MULTISTATE)
negative["stats"].update({"count": 7, "non_numeric": 1, "changes": 2})
ok("multistate-negative-sample", negative,
   "A multistate value with one sample of -1: on a discrete point it counts as non-numeric.")
bad("binary-fractional-min", "stats", with_changes(BINARY, ["stats", "min"], 0.5),
    "A binary value whose min is 0.5: such a sample counts as non-numeric.", also=["histogram"])
bad("life-safety-without-histogram", "histogram",
    with_changes(with_changes(MULTISTATE, ["source", "object_type"], 21), ["stats", "histogram"], DELETE),
    "A sampled life safety point with no histogram.")
ok("optional-histogram", with_changes(MULTISTATE, ["source", "object_type"], 45),
   "An object type where a histogram is optional (45), with one.")
ok("optional-histogram-absent",
   with_changes(with_changes(MULTISTATE, ["source", "object_type"], 45), ["stats", "histogram"], DELETE),
   "An object type where a histogram is optional (45), without one.")
bad("one-value-but-range", "stats", with_changes(ANALOG, ["stats", "distinct"], 1),
    "One distinct value, but min is less than max.")

# The order of checks, where a vector breaks two rules.
two = with_changes(with_changes(MINIMAL, ["point_id"], "01jd3x4q8v2n6m5r7t9w0y1z2a"),
                   ["first_seen"], "2026-02-30T00:00:00.000Z")
bad("bad-point-id-and-first-seen", "point_id", two,
    "A bad point id and a bad first_seen: point_id is checked first.", also=["timestamp"])
bad("coil-byte-order-and-reject", "modbus_layout",
    with_changes(with_changes(COIL, ["source", "byte_order"], "high_first"),
                 ["properties", "object_name"], fail("reject", code=1)),
    "A coil with a byte order and a Modbus reject reading: the source is checked first.", also=["reading_shape"])
bad("bad-window-end-and-negative-count", "timestamp",
    with_changes(with_changes(PRESENCE, ["stats", "window_end"], "2026-11-02T09:16:00Z"), ["stats", "count"], -1),
    "A malformed window_end and a negative count: window_end comes first in the table.", also=["out_of_range"])
bad("unknown-member-in-offered-reading", "unknown_field",
    with_changes(MINIMAL, ["properties"], {"object_name": {"status": "offered", "zz": 1}}),
    "An offered reading with no value and an unknown member: unknown members are checked first.",
    also=["reading_shape"])
bad("raw-no-charset-over-bound", "text_too_long",
    with_changes(MINIMAL, ["properties"], {"object_name": off({"hex": "1b" * 1025})}),
    "A BACnet raw form with no charset and over its bound: the bound is checked first.", also=["raw_text"])

# Noncharacters, a missing order and the priority array.
bad("noncharacter", "forbidden_character", sub(named, b"AHU/1", ("AHU" + chr(0xFFFF)).encode()),
    "A Unicode noncharacter written in a string.")
ok("noncharacter-raw", with_changes(MINIMAL, ["properties"], {"object_name": off({"charset": 0, "hex": "414855efbfbf"})}),
   "Text holding a Unicode noncharacter, carried in raw form.")
bad("undeclared-order-with-stats", "stats", undeclared_with_stats,
    "Statistics for a two-register value whose map declares no word or byte order.")
no_word_order = with_changes(with_changes(MODBUS, ["source", "word_order"], DELETE),
                             ["point_id"], "pt_01jd3x4q8v2n6m5r7t9w0y1z2p")
bad("undeclared-word-order-with-stats", "stats", no_word_order,
    "Statistics for a two-register value whose map declares a byte order but no word order.")
bad("undeclared-word-order-empty-stats", "stats",
    with_changes(no_word_order, ["stats"], {
        "window_start": "2026-11-02T09:10:00.000Z", "window_end": "2026-11-02T09:20:00.000Z",
        "count": 0, "failed": 3, "non_numeric": 0}),
    "Statistics with no samples for a two-register value whose map declares no word order: still not allowed.")

# A missing byte order: a register is decoded high byte first.
reg16 = copy.deepcopy(MODBUS)
reg16["point_id"] = "pt_01jd3x4q8v2n6m5r7t9w0y1z2k"
reg16["source"].update({"address": 3210, "count": 1, "data_type": "uint16"})
reg16["source"]["map"]["point"] = "voltage.l1"
for key in ("word_order", "byte_order", "scale"):
    del reg16["source"][key]
reg16["properties"] = {"object_name": off("Voltage L1-N"), "units_text": off("V")}
reg16["stats"] = stats_of([2301, 2302, 2302, 2299, 2300, 2301],
                          "2026-11-02T09:10:00.000Z", "2026-11-02T09:20:00.000Z",
                          "2026-11-02T09:10:00.000Z", "2026-11-02T09:19:00.000Z")
ok("modbus-uint16-no-byte-order", reg16,
   "A one-register Modbus value whose map declares no byte order, with statistics: the register is decoded high byte first, and byte_order stays absent.")
word_only = with_changes(with_changes(MODBUS, ["source", "byte_order"], DELETE),
                         ["point_id"], "pt_01jd3x4q8v2n6m5r7t9w0y1z2n")
ok("modbus-word-order-only", word_only,
   "A two-register Modbus value whose map declares a word order and no byte order, with statistics.")
# Data types of a later minor version: the rules that depend on the data
# type are not checked for them.
later_type = copy.deepcopy(reg16)
later_type["format"] = LATER
later_type["point_id"] = "pt_01jd3x4q8v2n6m5r7t9w0y1z2m"
later_type["source"].update({"address": 3300, "count": 4, "data_type": "string", "encoding": "ascii"})
later_type["source"]["map"]["point"] = "device.serial"
later_type["properties"] = {"object_name": off("Serial number")}
later_type["stats"] = {
    "window_start": "2026-11-02T09:10:00.000Z", "window_end": "2026-11-02T09:20:00.000Z",
    "count": 6, "failed": 0, "non_numeric": 6, "changes": 0,
    "first": "2026-11-02T09:10:00.000Z", "last": "2026-11-02T09:19:00.000Z"}
ok("modbus-later-minor-data-type", later_type,
   "A 1.999 record of four Modbus registers with a data type and a member this reader does not know, no word order, and statistics: the rule that a value of several registers needs a word order is not checked for an unknown data type.")
later_bit = copy.deepcopy(reg16)
later_bit["format"] = LATER
later_bit["point_id"] = "pt_01jd3x4q8v2n6m5r7t9w0y1z2q"
later_bit["source"].update({"address": 3301, "data_type": "bit", "bit": 3})
later_bit["source"]["map"]["point"] = "alarm.overvoltage"
later_bit["properties"] = {"object_name": off("Overvoltage alarm")}
later_bit["stats"] = stats_of([0, 0, 1, 1, 0, 0],
                              "2026-11-02T09:10:00.000Z", "2026-11-02T09:20:00.000Z",
                              "2026-11-02T09:10:00.000Z", "2026-11-02T09:19:00.000Z")
later_bit["stats"]["histogram"] = [{"state": 0, "count": 4}, {"state": 1, "count": 2}]
ok("modbus-later-minor-histogram", later_bit,
   "A 1.999 record of a Modbus register of an unknown data type, a single bit, with a two-state histogram: a histogram is forbidden only for registers of the data types this version defines.")
later_coils = copy.deepcopy(COIL)
later_coils["format"] = LATER
later_coils["point_id"] = "pt_01jd3x4q8v2n6m5r7t9w0y1z2r"
later_coils["source"].update({"count": 8, "data_type": "packed_bits"})
later_coils["last_seen"] = "2026-11-02T09:10:00.000Z"
later_coils["stats"] = stats_of([5, 5, 133, 133],
                                "2026-11-02T09:00:00.000Z", "2026-11-02T09:10:00.000Z",
                                "2026-11-02T09:00:00.000Z", "2026-11-02T09:09:00.000Z")
ok("modbus-later-minor-coils", later_coils,
   "A 1.999 record of eight coils of an unknown data type with statistics and no histogram: a histogram is required only for coils of the data types this version defines.")
bad("flagged-on-modbus", "stats",
    with_changes(MODBUS, ["stats", "flagged"], {"in_alarm": 0, "fault": 0, "overridden": 0, "out_of_service": 0}),
    "Status flag counts, which are BACnet's, on a Modbus point.")

# Objects that are empty but are not properties or a device block: each
# lacks a required member.
bad("empty-reading", "missing_field", with_changes(MINIMAL, ["properties"], {"object_name": {}}),
    "An empty reading: its status is missing.")
bad("empty-source", "missing_field", with_changes(MINIMAL, ["source"], {}), "An empty source: its kind is missing.")
bad("empty-stats", "missing_field", with_changes(MINIMAL, ["stats"], {}),
    "Empty statistics: window_start is missing.")
bad("empty-raw-form", "missing_field", with_changes(COIL, ["properties", "object_name"], off({})),
    "An empty raw-form text in a Modbus record, where it needs no charset: its hex is missing.")

# Bad hex in a raw form is a raw-form rule, checked after unknown members
# and the bound.
bad("raw-bad-hex-unknown-member", "unknown_field",
    with_changes(MINIMAL, ["properties"], {"object_name": off({"charset": 0, "hex": "ZZ", "zz": 1})}),
    "A raw form with bad hex and an unknown member: unknown members are checked first.", also=["raw_text"])
bad("raw-bad-hex-over-bound", "text_too_long",
    with_changes(MINIMAL, ["properties"], {"object_name": off({"charset": 1, "hex": "Z" * 2050})}),
    "A raw form with bad hex over the bound of a name: the bound is checked first.", also=["raw_text"])

# Several problems at one key: its name comes before its order.
bad("key-name-and-order", "key_name", sub(canonical(future), b'"object_type":0', b'"object_type":0,"A":1'),
    "A key that breaks the key pattern and is out of order, in a 1.999 record: the key's name is checked first.",
    also=["key_order"])

# A raw form's bound is measured in bytes of its hex text, even when that
# text is not hex at all.
bad("raw-bad-hex-two-byte-characters", "text_too_long",
    with_changes(MINIMAL, ["properties"], {"object_name": off({"charset": 1, "hex": "é" * 1025})}),
    "A raw form whose hex is 1025 two-byte characters: 2050 bytes, so it is over the bound before it is bad hex.",
    also=["raw_text"])

# Each pair of sample times is checked on its own, before the presence
# rules of rule 28.
no_last = with_changes(with_changes(ANALOG, ["stats", "first"], "2026-11-02T09:59:00.000Z"), ["stats", "last"], DELETE)
bad("first-before-window-without-last", "time_order", no_last,
    "A first sample before the window starts, and no last: the pair is checked though last is missing.", also=["stats"])
bad("no-samples-first-before-window", "time_order",
    with_changes(PRESENCE, ["stats", "first"], "2026-11-02T09:14:00.000Z"),
    "No samples, and a first sample time before the window starts.", also=["stats"])
no_first = with_changes(with_changes(ANALOG, ["stats", "last"], "2026-11-02T10:31:00.000Z"), ["stats", "first"], DELETE)
bad("last-after-window-without-first", "time_order", no_first,
    "A last sample after the window ends, and no first.", also=["stats"])
bad("priority-array-on-modbus", "reading_shape",
    with_changes(COIL, ["properties", "priority_array"], off(16)), "A priority array on a Modbus point.")

# Withheld readings: the writer read the property and holds the value back
# under its data policy. The status has no other member.
ok("withheld-object-name",
   with_changes(with_changes(MINIMAL, ["properties"], {"object_name": withheld(), "units": off(62)}),
                ["point_id"], "pt_01jd3x4q8v2n6m5r7t9w0y1z2s"),
   "A BACnet object whose name the writer read and withholds under its data policy.")
ok("withheld-modbus-device",
   with_changes(with_changes(MODBUS, ["source", "device", "product_name"], withheld()),
                ["point_id"], "pt_01jd3x4q8v2n6m5r7t9w0y1z2t"),
   "A withheld reading in a Modbus device block, beside offered, not offered and failed ones.")
several = copy.deepcopy(ANALOG)
several["point_id"] = "pt_01jd3x4q8v2n6m5r7t9w0y1z2v"
several["source"]["device"]["location"] = withheld()
several["source"]["device"]["object_name"] = withheld()
for key in ("object_name", "description", "device_type", "units"):
    several["properties"][key] = withheld()
ok("withheld-several", several,
   "Several withheld readings, in properties and in the BACnet device block, of text and of numbers; the statistics are not affected.")
for name, reading, rule, also, what in [
    ("withheld-with-value", {"status": "withheld", "value": "AHU-1 SAT"}, "reading_shape", (),
     "A withheld reading that carries the value."),
    ("withheld-with-reason", {"status": "withheld", "reason": "other"}, "reading_shape", (),
     "A withheld reading with a failure reason."),
    ("withheld-with-basis", {"status": "withheld", "basis": "property_list"}, "reading_shape", (),
     "A withheld reading with a not-offered basis."),
    ("withheld-unknown-member", {"status": "withheld", "zz": 1}, "unknown_field", (),
     "A withheld reading with a member 1.0 does not define."),
    ("withheld-value-wrong-type", {"status": "withheld", "value": 42}, "wrong_type", ("reading_shape",),
     "A withheld reading with a value of the wrong type: the value's type is checked before the reading's shape."),
]:
    bad(name, rule, with_changes(MINIMAL, ["properties"], {"object_name": reading}), what, also=also)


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
    open(os.path.join(out, "manifest.json"), "w", encoding="utf-8").write(text)
    powers = [[e, es_number(2.0 ** e)] for e in range(-1074, 1024)]
    table = {
        "about": "The canonical text of every positive power of two, 2^-1074 to 2^1023, as [exponent, text]. Written by spec/evidence/generator/gen.py from Python's shortest round-trip digits.",
        "values": powers,
    }
    lines = ",\n".join("    " + json.dumps(row) for row in powers)
    header = json.dumps({"about": table["about"]}, ensure_ascii=False)[:-1]
    text = header + ',\n  "values": [\n' + lines + "\n  ]\n}\n"
    assert json.loads(text) == table
    open(os.path.join(out, "powers-of-two.json"), "w", encoding="utf-8").write(text)
    print(len(valid), "valid,", len(invalid), "invalid,", len(powers), "powers of two")


main(sys.argv[1])
