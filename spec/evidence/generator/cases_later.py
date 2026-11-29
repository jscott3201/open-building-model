"""Vectors, part 2: the order of checks where a vector breaks two rules,
and the cases added in later rounds of review. Imported by gen.py after
cases_base.py."""

import copy

from canon import canonical
from records import (
    ANALOG, COIL, DELETE, LATER, MINIMAL, MODBUS, PRESENCE,
    fail, off, stats_of, with_changes, withheld,
)
from registry import bad, ok, sub
from cases_base import future, named, undeclared_with_stats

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

# A Modbus point's declared limits are the map's numbers, in the map's
# units; its statistics are raw. Only scaled statistics compare with them.
limits = copy.deepcopy(MODBUS)
limits["point_id"] = "pt_01jd3x4q8v2n6m5r7t9w0y1z2w"
limits["source"].update({"address": 3220, "count": 1, "data_type": "uint16", "scale": 0.1})
limits["source"]["map"]["point"] = "voltage.l2"
for key in ("word_order", "byte_order"):
    del limits["source"][key]
limits["properties"] = {
    "object_name": off("Voltage L2-N"), "units_text": off("V"),
    "min_present_value": off(0), "max_present_value": off(300), "cov_increment": off(0.5),
}
limits["stats"] = stats_of([2290, 2301, 2310, 2305],
                           "2026-11-02T09:10:00.000Z", "2026-11-02T09:20:00.000Z",
                           "2026-11-02T09:10:00.000Z", "2026-11-02T09:19:00.000Z")
ok("modbus-scaled-limits", limits,
   "A Modbus register with scale 0.1, declared limits of 0 to 300 V and raw statistics of 2290 to 2310: the limits are the map's numbers in its units and the statistics are raw, so they agree only once the statistics are scaled (229 to 231 V).")

# A member of a later minor version on a withheld reading is preserved.
later_withheld = copy.deepcopy(future)
later_withheld["point_id"] = "pt_01jd3x4q8v2n6m5r7t9w0y1z2x"
later_withheld["properties"]["object_name"] = {"status": "withheld", "policy_ref": "rule-4"}
ok("withheld-later-minor", later_withheld,
   "A 1.999 record whose withheld reading carries a member this reader does not know: it is preserved, since only the members this version defines are forbidden.")
