"""The lists of vectors the generator writes, and the helpers that add to
them. The cases are in cases_base.py, cases_later.py and cases_limits.py;
gen.py writes them out in the order they were added."""

from canon import canonical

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
