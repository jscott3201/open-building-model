"""A second, independent canonical encoder for the evidence record vectors.

Numbers: shortest round-trip digits from Python's repr (David Gay's
algorithm), laid out in the ECMAScript form the specification defines.
"""

import hashlib

BS = chr(92)


def es_number(v):
    if isinstance(v, bool):
        raise TypeError("bool")
    if isinstance(v, int):
        assert -(2**53) <= v <= 2**53, v
        return str(v)
    assert v == v and v not in (float("inf"), float("-inf")), v
    if v == 0:
        return "0"
    sign = "-" if v < 0 else ""
    r = repr(abs(v))
    if "e" in r:
        m, e = r.split("e")
        e = int(e)
    else:
        m, e = r, 0
    point = m.index(".") if "." in m else len(m)
    digits = m.replace(".", "")
    lead = len(digits) - len(digits.lstrip("0"))
    digits = digits.lstrip("0")
    point -= lead
    digits = digits.rstrip("0") or "0"
    k = len(digits)
    n = point + e
    if k <= n <= 21:
        out = digits + "0" * (n - k)
    elif 0 < n <= 21:
        out = digits[:n] + "." + digits[n:]
    elif -6 < n <= 0:
        out = "0." + "0" * (-n) + digits
    else:
        exp = n - 1
        es = ("+" if exp >= 0 else "-") + str(abs(exp))
        out = digits[0] + ("." + digits[1:] if k > 1 else "") + "e" + es
    assert float(sign + out) == v, (v, out)
    return sign + out


def enc_str(s):
    out = ['"']
    for c in s:
        if c == '"':
            out.append(BS + '"')
        elif c == BS:
            out.append(BS + BS)
        elif c == "\t":
            out.append(BS + "t")
        elif c == "\n":
            out.append(BS + "n")
        elif c == "\r":
            out.append(BS + "r")
        else:
            out.append(c)
    out.append('"')
    return "".join(out)


def enc(v):
    if v is None:
        return "null"
    if v is True:
        return "true"
    if v is False:
        return "false"
    if isinstance(v, (int, float)):
        return es_number(v)
    if isinstance(v, str):
        return enc_str(v)
    if isinstance(v, list):
        return "[" + ",".join(enc(x) for x in v) + "]"
    if isinstance(v, dict):
        keys = sorted(v, key=lambda k: k.encode("utf-8"))
        return "{" + ",".join(enc_str(k) + ":" + enc(v[k]) for k in keys) + "}"
    raise TypeError(type(v))


def canonical(v):
    return enc(v).encode("utf-8")


def digest(b):
    return "obm:evidence1:" + hashlib.sha256(b).hexdigest()


def self_test():
    cases = {
        0.0: "0", -0.0: "0", 1.0: "1", -1.5: "-1.5", 0.1: "0.1", 1e-7: "1e-7",
        0.000001: "0.000001", 1e20: "100000000000000000000", 1e21: "1e+21",
        1e23: "1e+23", 5e-324: "5e-324", 1.7976931348623157e308: "1.7976931348623157e+308",
        123456789012345680000.0: "123456789012345680000", 21.299999237060547: "21.299999237060547",
    }
    for v, t in cases.items():
        assert es_number(v) == t, (v, es_number(v), t)


self_test()
