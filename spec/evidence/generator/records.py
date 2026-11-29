"""Valid base records for the vectors. All names, addresses and ids are invented."""

import copy
import struct

BS = chr(92)
F10 = "obm-evidence/1.0"
LATER = "obm-evidence/1.999"


def f32(x):
    return struct.unpack(">f", struct.pack(">f", x))[0]


def stats_of(samples, start, end, first, last):
    """Statistics of numeric samples, as section 9 defines them; mean clamped."""
    lo, hi = min(samples), max(samples)
    mean = min(max(sum(samples) / len(samples), lo), hi)
    changes = sum(1 for a, b in zip(samples, samples[1:]) if a != b)
    return {
        "window_start": start, "window_end": end,
        "count": len(samples), "failed": 0, "non_numeric": 0,
        "first": first, "last": last, "changes": changes,
        "min": lo, "max": hi, "mean": mean, "distinct": len(set(samples)),
    }


def off(v):
    return {"status": "offered", "value": v}


def nof(basis):
    return {"status": "not_offered", "basis": basis}


def withheld():
    return {"status": "withheld"}


def fail(reason, **kw):
    r = {"status": "failed", "reason": reason}
    r.update(kw)
    return r


MINIMAL = {
    "format": F10,
    "point_id": "pt_01jd3x4q8v2n6m5r7t9w0y1z2a",
    "source": {"kind": "bacnet", "device_instance": 1201, "mac": "c0000202bac0",
               "object_type": 0, "object_instance": 3},
    "first_seen": "2026-11-02T09:15:00.000Z",
    "last_seen": "2026-11-02T09:15:00.000Z",
}

BACNET_DEVICE = {
    "object_name": off("RTU-03 Controller"),
    "description": off("Rooftop unit 3, east wing"),
    "location": off("Roof, grid C4"),
    "vendor_identifier": off(999),
    "vendor_name": off("Example Controls Ltd"),
    "model_name": off("EC-400"),
    "firmware_revision": off("4.2.1"),
    "application_software_version": off("RTU-HP v7"),
    "database_revision": off(118),
}

ANALOG = {
    "format": F10,
    "point_id": "pt_01jd3x4q8v2n6m5r7t9w0y1z2b",
    "source": {"kind": "bacnet", "device_instance": 30003, "network": 2001, "mac": "21",
               "object_type": 0, "object_instance": 1, "device": BACNET_DEVICE},
    "first_seen": "2026-10-01T08:00:00.000Z",
    "last_seen": "2026-11-02T10:30:00.000Z",
    "properties": {
        "object_name": off("RTU3.SA-T"),
        "description": off("Supply air temperature"),
        "device_type": off("10K type II thermistor"),
        "profile_name": nof("unknown_property"),
        "units": off(62),
        "min_present_value": off(f32(-40.0)),
        "max_present_value": off(f32(121.3)),
        "cov_increment": off(f32(0.1)),
        "priority_array": nof("property_list"),
        "out_of_service": off(False),
        "reliability": off(0),
    },
    "stats": {
        "window_start": "2026-11-02T10:00:00.000Z",
        "window_end": "2026-11-02T10:30:00.000Z",
        "count": 30, "failed": 1, "non_numeric": 0,
        "first": "2026-11-02T10:00:00.000Z", "last": "2026-11-02T10:29:00.000Z",
        "changes": 27, "min": f32(12.8), "max": f32(14.1), "mean": 13.426666577657064,
        "distinct": 11,
        "flagged": {"in_alarm": 0, "fault": 0, "overridden": 2, "out_of_service": 0},
    },
}

BINARY = {
    "format": F10,
    "point_id": "pt_01jd3x4q8v2n6m5r7t9w0y1z2c",
    "source": {"kind": "bacnet", "device_instance": 30003, "network": 2001, "mac": "21",
               "object_type": 5, "object_instance": 2},
    "first_seen": "2026-10-01T08:00:00.000Z",
    "last_seen": "2026-11-02T10:30:00.000Z",
    "properties": {
        "object_name": off("RTU3.SF-C"),
        "description": off("Supply fan start/stop command"),
        "inactive_text": off("Off"),
        "active_text": off("On"),
        "relinquish_default": off(0),
        "priority_array": off(16),
        "out_of_service": off(False),
        "reliability": off(0),
    },
    "stats": {
        "window_start": "2026-11-02T10:00:00.000Z",
        "window_end": "2026-11-02T10:30:00.000Z",
        "count": 60, "failed": 0, "non_numeric": 0,
        "first": "2026-11-02T10:00:00.000Z", "last": "2026-11-02T10:29:30.000Z",
        "changes": 2, "min": 0, "max": 1, "mean": 0.6666666666666666, "distinct": 2,
        "histogram": [{"state": 0, "count": 20}, {"state": 1, "count": 40}],
        "flagged": {"in_alarm": 0, "fault": 0, "overridden": 0, "out_of_service": 0},
    },
}

MULTISTATE = {
    "format": F10,
    "point_id": "pt_01jd3x4q8v2n6m5r7t9w0y1z2d",
    "source": {"kind": "bacnet", "device_instance": 30003, "network": 2001, "mac": "21",
               "object_type": 19, "object_instance": 7},
    "first_seen": "2026-10-01T08:00:00.000Z",
    "last_seen": "2026-11-02T10:30:00.000Z",
    "properties": {
        "object_name": off("RTU3.OCC-MODE"),
        "description": off(""),
        "state_text": off(["Occupied", "Unoccupied", "Standby"]),
        "number_of_states": off(3),
        "relinquish_default": off(2),
        "priority_array": off(16),
    },
    "stats": {
        "window_start": "2026-11-02T10:00:00.000Z",
        "window_end": "2026-11-02T10:30:00.000Z",
        "count": 6, "failed": 0, "non_numeric": 0,
        "first": "2026-11-02T10:00:00.000Z", "last": "2026-11-02T10:25:00.000Z",
        "changes": 1, "min": 1, "max": 3, "mean": 1.6666666666666667, "distinct": 2,
        "histogram": [{"state": 1, "count": 4}, {"state": 3, "count": 2}],
    },
}

MODBUS = {
    "format": F10,
    "point_id": "pt_01jd3x4q8v2n6m5r7t9w0y1z2e",
    "source": {
        "kind": "modbus", "endpoint": "192.0.2.10:502", "unit_id": 7,
        "register_kind": "holding_register", "address": 3203, "count": 2,
        "data_type": "uint32", "word_order": "low_first", "byte_order": "high_first",
        "scale": 0.1,
        "map": {"sha256": "5d41402abc4b2a76b9719d911017c592ae8f1b7e5c3d2a19f0e7c6b5a4938271",
                "id": "invented-meters/model-a", "point": "energy.import.total"},
        "device": {"vendor_name": off("Example Meters"), "product_code": off("EXAMPLE-3P"),
                   "revision": off("v1.04"), "product_name": nof("device_identification"),
                   "model_name": fail("error", code=2)},
    },
    "first_seen": "2026-11-02T09:00:00.000Z",
    "last_seen": "2026-11-02T09:20:00.000Z",
    "properties": {
        "object_name": off("Total import energy"),
        "description": nof("register_map"),
        "units_text": off("kWh"),
    },
    # Over the raw decoded values, before the declared scale.
    "stats": stats_of([182345, 182345, 182346, 182346, 182347, 182348, 182348, 182349,
                       182350, 182351, 182351],
                      "2026-11-02T09:10:00.000Z", "2026-11-02T09:20:00.000Z",
                      "2026-11-02T09:10:00.000Z", "2026-11-02T09:20:00.000Z"),
}

COIL = {
    "format": F10,
    "point_id": "pt_01jd3x4q8v2n6m5r7t9w0y1z2f",
    "source": {
        "kind": "modbus", "endpoint": "gateway-2.example.invalid:502", "unit_id": 12,
        "register_kind": "coil", "address": 0, "count": 1, "data_type": "bool",
        "map": {"sha256": "0f0e0d0c0b0a09080706050403020100f0e0d0c0b0a090807060504030201000"},
    },
    "first_seen": "2026-11-02T09:00:00.000Z",
    "last_seen": "2026-11-02T09:00:00.000Z",
    "properties": {"object_name": off("Pump 2 enable")},
}

PRESENCE = {
    "format": F10,
    "point_id": "pt_01jd3x4q8v2n6m5r7t9w0y1z2g",
    "source": {"kind": "bacnet", "device_instance": 4194302, "mac": "c0000203bac0",
               "object_type": 2, "object_instance": 4194302},
    "first_seen": "2026-11-02T09:15:00.000Z",
    "last_seen": "2026-11-02T09:16:00.000Z",
    "properties": {
        "description": off(""),
        "state_text": off([]),
        "device_type": nof("unknown_property"),
        "profile_name": fail("timeout"),
        "units": fail("error", **{"class": 2, "code": 27}),
        "object_name": fail("reject", code=9),
        "cov_increment": fail("abort", code=4),
        "active_text": fail("too_long", length=300),
        "inactive_text": fail("undecodable"),
        "number_of_states": fail("unexpected_type"),
        "reliability": fail("other"),
    },
    "stats": {
        "window_start": "2026-11-02T09:15:00.000Z",
        "window_end": "2026-11-02T09:16:00.000Z",
        "count": 0, "failed": 4, "non_numeric": 0,
    },
}


def with_changes(base, path, value):
    """Returns a deep copy of base with the member at path set (or removed if value is DELETE)."""
    r = copy.deepcopy(base)
    node = r
    for key in path[:-1]:
        node = node[key]
    if value is DELETE:
        del node[path[-1]]
    else:
        node[path[-1]] = value
    return r


DELETE = object()
