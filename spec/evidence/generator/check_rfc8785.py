"""Checks that every valid evidence record vector is canonical under RFC 8785.

An independent check, standard library only, sharing no code with the
generator or the Rust crate: it parses each valid vector, writes it again
under the rules of RFC 8785 (the JSON Canonicalization Scheme) and the
I-JSON limits it relies on, and requires the bytes to come out unchanged.
It also checks the canonical text of every power of two in
powers-of-two.json. From the repository root:

    python3 -B spec/evidence/generator/check_rfc8785.py spec/evidence/vectors

It exits non-zero on any difference.
"""

import decimal
import json
import os
import sys


class NotIJson(Exception):
    """The value is outside I-JSON, which RFC 8785 requires."""


def no_duplicates(pairs):
    keys = [key for key, _ in pairs]
    if len(set(keys)) != len(keys):
        raise NotIJson("duplicate key")
    return dict(pairs)


def reject_constant(name):
    raise NotIJson("non-finite number " + name)


def is_noncharacter(code):
    return 0xFDD0 <= code <= 0xFDEF or code & 0xFFFE == 0xFFFE


def jcs_string(text):
    out = ['"']
    for char in text:
        code = ord(char)
        if 0xD800 <= code <= 0xDFFF or is_noncharacter(code):
            raise NotIJson("surrogate or noncharacter U+%04X" % code)
        if char == '"':
            out.append('\\"')
        elif char == "\\":
            out.append("\\\\")
        elif char == "\b":
            out.append("\\b")
        elif char == "\f":
            out.append("\\f")
        elif char == "\n":
            out.append("\\n")
        elif char == "\r":
            out.append("\\r")
        elif char == "\t":
            out.append("\\t")
        elif code < 0x20:
            out.append("\\u%04x" % code)
        else:
            out.append(char)
    out.append('"')
    return "".join(out)


def jcs_number(value):
    """ECMAScript Number.prototype.toString, from the shortest digits."""
    value = float(value)
    if value != value or value in (float("inf"), float("-inf")):
        raise NotIJson("non-finite number")
    if value == 0:
        return "0"
    sign, digits, exponent = decimal.Decimal(repr(abs(value))).normalize().as_tuple()
    digits = "".join(str(digit) for digit in digits)
    k = len(digits)
    n = k + exponent
    prefix = "-" if value < 0 else ""
    if k <= n <= 21:
        return prefix + digits + "0" * (n - k)
    if 0 < n <= 21:
        return prefix + digits[:n] + "." + digits[n:]
    if -6 < n <= 0:
        return prefix + "0." + "0" * (-n) + digits
    mark = "+" if n - 1 >= 0 else "-"
    mantissa = digits[0] + ("." + digits[1:] if k > 1 else "")
    return prefix + mantissa + "e" + mark + str(abs(n - 1))


def jcs(value):
    if value is None:
        return "null"
    if value is True:
        return "true"
    if value is False:
        return "false"
    if isinstance(value, (int, float)):
        return jcs_number(value)
    if isinstance(value, str):
        return jcs_string(value)
    if isinstance(value, list):
        return "[" + ",".join(jcs(item) for item in value) + "]"
    keys = sorted(value, key=lambda key: key.encode("utf-16-be"))
    return "{" + ",".join(jcs_string(key) + ":" + jcs(value[key]) for key in keys) + "}"


def main(folder):
    failures = 0
    names = sorted(os.listdir(os.path.join(folder, "valid")))
    for name in names:
        data = open(os.path.join(folder, "valid", name), "rb").read()
        try:
            parsed = json.loads(data.decode("utf-8"), object_pairs_hook=no_duplicates,
                                parse_constant=reject_constant)
            again = jcs(parsed).encode("utf-8")
        except (NotIJson, ValueError) as error:
            print("not I-JSON:", name, error)
            failures += 1
            continue
        if again != data:
            print("not RFC 8785 canonical:", name)
            failures += 1
    table = json.load(open(os.path.join(folder, "powers-of-two.json"), encoding="utf-8"))
    for exponent, text in table["values"]:
        if jcs_number(2.0 ** exponent) != text:
            print("power of two differs: 2^%d" % exponent)
            failures += 1
    print("%d valid vectors and %d powers of two checked, %d differences"
          % (len(names), len(table["values"]), failures))
    return 1 if failures else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1]))
