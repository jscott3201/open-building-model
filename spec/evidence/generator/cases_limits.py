"""Vectors, part 3: the record size limit, the largest record of the fields
format 1.0 defines, and writers whose clocks were wrong. Imported by gen.py
after cases_later.py."""

from canon import canonical
from records import ANALOG, MINIMAL, off, with_changes
from registry import bad, ok

# ------------------------------------------------- the largest record
# The largest valid record of format 1.0 that has a source kind this
# version defines (section 10.1): a BACnet record with every optional
# member present and every value at its longest canonical text.
LIMIT = 245760
LARGEST = 184844
MOST = 9007199254740991  # the largest count, 2^53 - 1


def longest_text(bound):
    """An offered text at its bound in the longest form: raw, since each
    byte is two hex digits, with a three-digit character set number."""
    return off({"charset": 255, "hex": "ff" * bound})


# The longest reading that is not a text: longer than any offered number,
# and than a failure with an error class and code.
LONGEST_OTHER = {"status": "failed", "reason": "too_long", "length": MOST}
END_OF_TIME = "9999-12-31T23:59:59.999Z"
# The histogram: 256 states of ten digits each. The counts of the entries
# and `non_numeric` add up to `count`, which is at most 2^53 - 1; the most
# digits 257 such numbers can have is 71 of fifteen digits and 186 of
# fourteen.
FIRST_STATE = 4294967040
ENTRY_COUNTS = [100000000000000] * 71 + [10000000000000] * 185
NUMERIC = 8950000000000000
assert sum(ENTRY_COUNTS) == NUMERIC and len(ENTRY_COUNTS) == 256
NON_NUMERIC = 57199254740991
assert NUMERIC + NON_NUMERIC == MOST

largest = {
    "format": "obm-evidence/1.0",
    "point_id": "pt_7zzzzzzzzzzzzzzzzzzzzzzzzz",
    "first_seen": END_OF_TIME,
    "last_seen": END_OF_TIME,
    "source": {
        "kind": "bacnet", "device_instance": 4194302, "network": 65534, "mac": "ff" * 18,
        "object_type": 1023, "object_instance": 4194302,
        "device": {
            "object_name": longest_text(1024),
            "description": longest_text(4096),
            "location": longest_text(4096),
            "vendor_identifier": LONGEST_OTHER,
            "vendor_name": longest_text(256),
            "model_name": longest_text(256),
            "firmware_revision": longest_text(256),
            "application_software_version": longest_text(256),
            "database_revision": LONGEST_OTHER,
        },
    },
    "properties": {
        "object_name": longest_text(1024),
        "description": longest_text(4096),
        "device_type": longest_text(256),
        "profile_name": longest_text(256),
        "units": LONGEST_OTHER,
        "units_text": longest_text(256),
        "inactive_text": longest_text(256),
        "active_text": longest_text(256),
        "state_text": off([{"charset": 255, "hex": "ff" * 256}] * 256),
        "number_of_states": LONGEST_OTHER,
        "min_present_value": LONGEST_OTHER,
        "max_present_value": LONGEST_OTHER,
        "cov_increment": LONGEST_OTHER,
        "relinquish_default": LONGEST_OTHER,
        "priority_array": LONGEST_OTHER,
        "out_of_service": LONGEST_OTHER,
        "reliability": LONGEST_OTHER,
    },
    "stats": {
        "window_start": END_OF_TIME, "window_end": END_OF_TIME,
        "count": MOST, "failed": MOST, "non_numeric": NON_NUMERIC,
        "first": END_OF_TIME, "last": END_OF_TIME, "changes": MOST - 1,
        "min": FIRST_STATE, "max": FIRST_STATE + 255, "mean": 4294967040.0000005, "distinct": 256,
        "histogram": [{"state": FIRST_STATE + i, "count": count} for i, count in enumerate(ENTRY_COUNTS)],
        "flagged": {"in_alarm": MOST, "fault": MOST, "overridden": MOST, "out_of_service": MOST},
    },
}
assert len(canonical(largest)) == LARGEST, len(canonical(largest))
ok("largest-defined-record", largest,
   "The largest record of format 1.0 with a source kind it defines, 184844 bytes: a BACnet record with every optional member present, every text at its bound in raw form, 256 state texts, a 256-entry histogram and every number at its longest text. It is under the limit of 245760 bytes.")

# ------------------------------------------------- the size limit
# A record of exactly the limit, and one byte over. Only an extension kind
# (or preserved fields of a later minor version) can reach the limit, so
# the padding is the members of an extension source: 29 strings of 8192
# bytes and one that makes up the rest.
REST_AT_LIMIT = 7913


def padded(rest):
    return with_changes(MINIMAL, ["source"],
                        {"kind": "x-padding", "pad": ["p" * 8192] * 29 + ["p" * rest]})


at_limit = padded(REST_AT_LIMIT)
assert len(canonical(at_limit)) == LIMIT, len(canonical(at_limit))
ok("size-limit-exact", at_limit,
   "A record of exactly 245760 bytes, the limit: a 1.0 record whose extension source holds padding.")
over_limit = padded(REST_AT_LIMIT + 1)
assert len(canonical(over_limit)) == LIMIT + 1, len(canonical(over_limit))
bad("size-limit-plus-one", "too_large", over_limit,
    "A record of 245761 bytes, one over the limit; it breaks no other rule.")

# ------------------------------------------------- wrong clocks
# No time of one scan is compared with a time of another, and first_seen
# and last_seen are compared with nothing (section 6.2). These five were
# invalid, or would have been, when last_seen could not be before
# first_seen, no sample could be before first_seen and the last sample
# could not be after last_seen.
ok("last-seen-before-first-seen", with_changes(MINIMAL, ["last_seen"], "2026-11-02T09:14:59.999Z"),
   "last_seen one millisecond before first_seen: the two are not compared.")
ok("sample-before-first-seen", with_changes(ANALOG, ["first_seen"], "2026-11-02T10:05:00.000Z"),
   "A sampling window that starts before first_seen, with samples before it: sample times are not compared with first_seen.")
ahead = with_changes(with_changes(ANALOG, ["point_id"], "pt_01jd3x4q8v2n6m5r7t9w0y1z2y"),
                     ["first_seen"], "2031-03-09T17:42:11.250Z")
ok("clock-ahead-at-discovery", ahead,
   "A writer whose clock ran years ahead when it first saw the point, before its time was set: first_seen is after last_seen and after the whole sampling window, and the record is valid.")
back = with_changes(ANALOG, ["point_id"], "pt_01jd3x4q8v2n6m5r7t9w0y1z2z")
back["last_seen"] = "1970-01-01T00:42:10.000Z"
back["stats"].update({
    "window_start": "1970-01-01T00:12:10.000Z", "window_end": "1970-01-01T00:42:10.000Z",
    "first": "1970-01-01T00:12:10.000Z", "last": "1970-01-01T00:41:10.000Z"})
ok("clock-stepped-back-between-scans", back,
   "A writer whose clock was right when it first saw the point and had fallen back to 1970 by a later scan: last_seen and the sampling window are before first_seen, the order inside the window holds, and the record is valid.")
stepped = with_changes(with_changes(ANALOG, ["point_id"], "pt_01jd3x4q8v2n6m5r7t9w0y1z30"),
                       ["last_seen"], "2026-11-02T09:31:40.000Z")
ok("clock-stepped-back-after-window", stepped,
   "A writer whose clock was set back an hour between the last sample of the window and a property read made after it: last_seen is before the last sample and before the window starts, and the record is valid, since last_seen is compared with nothing.")

# The order inside one sampling window is still required. Each of its
# four comparisons has a vector that breaks that comparison and no other
# rule: window-reversed, first-before-window, last-sample-before-first
# and sample-outside-window.
bad("first-before-window", "time_order", with_changes(ANALOG, ["stats", "first"], "2026-11-02T09:59:00.000Z"),
    "A first sample one minute before the window starts, with the last sample inside it.")
swapped = with_changes(with_changes(ANALOG, ["stats", "first"], "2026-11-02T10:20:00.000Z"),
                       ["stats", "last"], "2026-11-02T10:10:00.000Z")
bad("last-sample-before-first", "time_order", swapped,
    "A last sample before the first sample, both inside the window.")
