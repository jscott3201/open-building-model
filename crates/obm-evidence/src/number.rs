//! The canonical number form (specification section 10.3).
//!
//! The digits are found by the definition in the specification: for 1 to
//! 17 digits in turn, the decimals of that many digits just below and just
//! above the value are tried, and the first length at which one reads back
//! wins, the closer one if both do. The standard library supplies only
//! correctly rounded arithmetic: `format!("{:.N$e}")` is the nearest
//! decimal of `N + 1` digits, ties to even, and `str::parse::<f64>` is
//! correctly rounded. The nearest decimal alone is not enough: at a power
//! of two the values that read back reach twice as far above the value as
//! below it, so the decimal on the far side can read back when the nearest
//! does not. The layout is written here, not taken from any library's
//! default formatting.

/// Returns the canonical text of `value`, or `None` if it is not finite.
pub(crate) fn format(value: f64) -> Option<String> {
    if !value.is_finite() {
        return None;
    }
    if value == 0.0 {
        return Some("0".to_owned());
    }
    let mut out = String::new();
    let magnitude = if value < 0.0 {
        out.push('-');
        -value
    } else {
        value
    };
    let (digits, n) = shortest(magnitude)?;
    lay_out(&mut out, &digits, n);
    Some(out)
}

/// Returns the shortest digit string `s` (no trailing zero) and the
/// exponent `n` such that `0.s × 10^n` reads back as `magnitude`.
fn shortest(magnitude: f64) -> Option<(Vec<u8>, i32)> {
    for precision in 0..17usize {
        let nearest = digits_of(&format!("{magnitude:.precision$e}"))?;
        // The nearest decimal is the closest; if it reads back it wins,
        // which also settles an exact tie in favour of the even one.
        if reads_back(&nearest, magnitude) {
            return normalise(nearest);
        }
        // Otherwise only the decimal on the other side of the value can
        // read back; the one beyond `nearest` on its own side cannot.
        for neighbour in [step_up(&nearest), step_down(&nearest)]
            .into_iter()
            .flatten()
        {
            if reads_back(&neighbour, magnitude) {
                return normalise(neighbour);
            }
        }
    }
    normalise(digits_of(&format!("{magnitude:.16e}"))?)
}

/// A decimal `d.ddd × 10^e` as its digits, all kept, and `e`.
type Decimal = (Vec<u8>, i32);

/// Reads `d.ddde±x` into its digits and exponent.
fn digits_of(text: &str) -> Option<Decimal> {
    let (mantissa, exponent) = text.split_once('e')?;
    let digits: Vec<u8> = mantissa.bytes().filter(u8::is_ascii_digit).collect();
    Some((digits, exponent.parse().ok()?))
}

/// The decimal one unit in the last digit above.
fn step_up((digits, exponent): &Decimal) -> Option<Decimal> {
    let mut digits = digits.clone();
    for digit in digits.iter_mut().rev() {
        if *digit == b'9' {
            *digit = b'0';
        } else {
            *digit += 1;
            return Some((digits, *exponent));
        }
    }
    // 9…9 became 0…0: it is 1 followed by zeros, one power higher.
    digits.insert(0, b'1');
    digits.pop();
    Some((digits, exponent + 1))
}

/// The decimal one unit in the last digit below, or `None` for zero.
fn step_down((digits, exponent): &Decimal) -> Option<Decimal> {
    let mut digits = digits.clone();
    for digit in digits.iter_mut().rev() {
        if *digit == b'0' {
            *digit = b'9';
        } else {
            *digit -= 1;
            break;
        }
    }
    let mut exponent = *exponent;
    if digits.first() == Some(&b'0') {
        // 10…0 became 09…9. The decimal of the same number of digits just
        // below 10…0 is 99…9, one power lower.
        digits.fill(b'9');
        exponent -= 1;
    }
    if digits.is_empty() || digits.iter().all(|digit| *digit == b'0') {
        return None;
    }
    Some((digits, exponent))
}

/// True if the decimal reads back as `magnitude`.
fn reads_back((digits, exponent): &Decimal, magnitude: f64) -> bool {
    let Some((first, rest)) = digits.split_first() else {
        return false;
    };
    let mut text = String::new();
    text.push(char::from(*first));
    if !rest.is_empty() {
        text.push('.');
        text.extend(rest.iter().map(|digit| char::from(*digit)));
    }
    text.push('e');
    text.push_str(&exponent.to_string());
    text.parse::<f64>().ok() == Some(magnitude)
}

/// Drops trailing zeros and gives `n`, the exponent of the first digit
/// plus one.
fn normalise((mut digits, exponent): Decimal) -> Option<(Vec<u8>, i32)> {
    while digits.len() > 1 && digits.last() == Some(&b'0') {
        digits.pop();
    }
    Some((digits, exponent + 1))
}

/// Writes the digits `s` with exponent `n` in the ECMAScript layout.
fn lay_out(out: &mut String, digits: &[u8], n: i32) {
    let k = i32::try_from(digits.len()).unwrap_or(i32::MAX);
    let push_digits = |out: &mut String, part: &[u8]| {
        out.extend(part.iter().map(|digit| char::from(*digit)));
    };
    if k <= n && n <= 21 {
        push_digits(out, digits);
        out.extend(std::iter::repeat_n(
            '0',
            usize::try_from(n - k).unwrap_or(0),
        ));
    } else if 0 < n && n <= 21 {
        let split = usize::try_from(n).unwrap_or(0);
        push_digits(out, &digits[..split]);
        out.push('.');
        push_digits(out, &digits[split..]);
    } else if -6 < n && n <= 0 {
        out.push_str("0.");
        out.extend(std::iter::repeat_n('0', usize::try_from(-n).unwrap_or(0)));
        push_digits(out, digits);
    } else {
        push_digits(out, &digits[..1]);
        if k > 1 {
            out.push('.');
            push_digits(out, &digits[1..]);
        }
        let e = n - 1;
        out.push('e');
        out.push(if e < 0 { '-' } else { '+' });
        out.push_str(&e.unsigned_abs().to_string());
    }
}

/// Returns true if `text` matches the JSON number grammar of RFC 8259.
pub(crate) fn is_json_number(text: &[u8]) -> bool {
    let mut i = 0;
    let at = |i: usize| text.get(i).copied();
    if at(i) == Some(b'-') {
        i += 1;
    }
    match at(i) {
        Some(b'0') => i += 1,
        Some(b'1'..=b'9') => {
            while matches!(at(i), Some(b'0'..=b'9')) {
                i += 1;
            }
        }
        _ => return false,
    }
    if at(i) == Some(b'.') {
        i += 1;
        if !matches!(at(i), Some(b'0'..=b'9')) {
            return false;
        }
        while matches!(at(i), Some(b'0'..=b'9')) {
            i += 1;
        }
    }
    if matches!(at(i), Some(b'e' | b'E')) {
        i += 1;
        if matches!(at(i), Some(b'+' | b'-')) {
            i += 1;
        }
        if !matches!(at(i), Some(b'0'..=b'9')) {
            return false;
        }
        while matches!(at(i), Some(b'0'..=b'9')) {
            i += 1;
        }
    }
    i == text.len()
}

#[cfg(test)]
mod tests {
    use super::{format, is_json_number};

    #[test]
    fn known_values_have_their_canonical_text() {
        for (value, text) in [
            (0.0, "0"),
            (-0.0, "0"),
            (1.0, "1"),
            (-1.5, "-1.5"),
            (21.5, "21.5"),
            (f64::from(21.3f32), "21.299999237060547"),
            (0.1, "0.1"),
            (0.000001, "0.000001"),
            (1e-7, "1e-7"),
            (1.5e-7, "1.5e-7"),
            (1e20, "100000000000000000000"),
            (1e21, "1e+21"),
            (1.25e21, "1.25e+21"),
            (123456789012345680000.0, "123456789012345680000"),
            (1e23, "1e+23"),
            (5e-324, "5e-324"),
            (f64::MAX, "1.7976931348623157e+308"),
            (f64::MIN_POSITIVE, "2.2250738585072014e-308"),
            (9007199254740991.0, "9007199254740991"),
            (4294967295.0, "4294967295"),
            (0.30000000000000004, "0.30000000000000004"),
        ] {
            assert_eq!(format(value).as_deref(), Some(text), "{value:e}");
        }
        assert_eq!(format(f64::NAN), None);
        assert_eq!(format(f64::INFINITY), None);
    }

    /// The exact decimal expansion of a positive finite value: its digits,
    /// with no trailing zeros, and the exponent of the first digit.
    fn exact(value: f64) -> (Vec<u8>, i32) {
        // A binary64 value has at most 767 significant decimal digits, so
        // 800 digits after the point are exact.
        normal(&format!("{value:.800e}"))
    }

    /// Reads any decimal text into its significant digits, with no leading
    /// or trailing zeros, and the exponent of the first digit.
    fn normal(text: &str) -> (Vec<u8>, i32) {
        let text = text.trim_start_matches('-');
        let (mantissa, exponent) = text.split_once(['e', 'E']).unwrap_or((text, "0"));
        let exponent: i32 = exponent.parse().expect("exponent");
        let point = mantissa.find('.').unwrap_or(mantissa.len());
        let all: Vec<u8> = mantissa.bytes().filter(u8::is_ascii_digit).collect();
        let leading = all.iter().take_while(|digit| **digit == b'0').count();
        let mut digits = all[leading..].to_vec();
        while digits.last() == Some(&b'0') {
            digits.pop();
        }
        let point = i32::try_from(point).expect("short");
        let leading = i32::try_from(leading).expect("short");
        (digits, point - 1 - leading + exponent)
    }

    fn text_of(digits: &[u8], exponent: i32) -> String {
        let mut text = String::from(char::from(digits[0]));
        text.push('.');
        text.extend(digits[1..].iter().map(|digit| char::from(*digit)));
        text.push_str(&format!("0e{exponent}"));
        text
    }

    fn reads_back(digits: &[u8], exponent: i32, value: f64) -> bool {
        text_of(digits, exponent).parse::<f64>().ok() == Some(value)
    }

    /// The decimals of `j` digits just below and just above `value`.
    /// A decimal as its digits and the exponent of the first digit.
    type Dec = (Vec<u8>, i32);

    fn bracket((digits, exponent): &Dec, j: usize) -> (Dec, Option<Dec>) {
        let exponent = *exponent;
        let mut floor: Vec<u8> = digits.iter().copied().take(j).collect();
        floor.resize(j, b'0');
        if digits.len() <= j {
            return ((floor, exponent), None);
        }
        let mut ceil = floor.clone();
        let mut carry = true;
        for digit in ceil.iter_mut().rev() {
            if *digit == b'9' {
                *digit = b'0';
            } else {
                *digit += 1;
                carry = false;
                break;
            }
        }
        let ceil = if carry {
            let mut up = vec![b'1'];
            up.resize(j, b'0');
            (up, exponent + 1)
        } else {
            (ceil, exponent)
        };
        ((floor, exponent), Some(ceil))
    }

    /// Positive values that test the edges: every power of two with its
    /// neighbours two units in the last place either side, and a spread of
    /// pseudo-random values.
    fn edge_values() -> Vec<f64> {
        let mut values = Vec::new();
        for exponent in -1074i32..=1023 {
            let bits: u64 = if exponent < -1022 {
                1u64 << u32::try_from(exponent + 1074).expect("small")
            } else {
                u64::try_from(exponent + 1023).expect("small") << 52
            };
            for delta in -2i64..=2 {
                let shifted = bits.checked_add_signed(delta);
                if let Some(value) = shifted.map(f64::from_bits)
                    && value.is_finite()
                    && value > 0.0
                {
                    values.push(value);
                }
            }
        }
        let mut state = 0x9e37_79b9_7f4a_7c15u64;
        for _ in 0..5_000 {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            let value = f64::from_bits(state).abs();
            if value.is_finite() && value > 0.0 {
                values.push(value);
            }
        }
        values
    }

    /// Checks the definition directly: the text reads back; no decimal of
    /// fewer digits, on either side of the value, reads back; and of the
    /// decimals of the chosen length that read back, the text is the
    /// closer, the even one on a tie.
    #[test]
    fn output_is_the_shortest_closest_decimal() {
        for value in edge_values() {
            let text = format(value).expect("finite");
            assert_eq!(text.parse::<f64>().ok(), Some(value), "{text}");
            let (chosen, chosen_exponent) = normal(&text);
            let k = chosen.len();
            let expansion = exact(value);
            for j in 1..k {
                let (floor, ceil) = bracket(&expansion, j);
                assert!(!reads_back(&floor.0, floor.1, value), "{text}: {j} digits");
                if let Some(ceil) = ceil {
                    assert!(!reads_back(&ceil.0, ceil.1, value), "{text}: {j} digits");
                }
            }
            let (floor, ceil) = bracket(&expansion, k);
            let Some(ceil) = ceil else {
                continue;
            };
            let candidates: Vec<(Vec<u8>, i32)> = [floor, ceil]
                .into_iter()
                .filter(|(digits, exponent)| reads_back(digits, *exponent, value))
                .collect();
            if candidates.len() == 2 {
                let rest = &expansion.0[k..];
                let half = rest.first().copied().cmp(&Some(b'5'));
                let want = match half {
                    std::cmp::Ordering::Less => &candidates[0],
                    std::cmp::Ordering::Greater => &candidates[1],
                    std::cmp::Ordering::Equal if rest.len() > 1 => &candidates[1],
                    std::cmp::Ordering::Equal => {
                        let last = candidates[0].0[k - 1];
                        if (last - b'0').is_multiple_of(2) {
                            &candidates[0]
                        } else {
                            &candidates[1]
                        }
                    }
                };
                assert_eq!(
                    normal(&text_of(&want.0, want.1)),
                    (chosen.clone(), chosen_exponent),
                    "{text}"
                );
            }
        }
    }

    #[test]
    fn powers_of_two_where_the_nearest_decimal_does_not_read_back() {
        assert_eq!(
            format(2f64.powi(-24)).as_deref(),
            Some("5.960464477539063e-8")
        );
        assert_eq!(
            format(2f64.powi(-44)).as_deref(),
            Some("5.684341886080802e-14")
        );
        assert_eq!(
            format(2f64.powi(89)).as_deref(),
            Some("6.189700196426902e+26")
        );
        // An exact tie at 17 digits goes to the even digit.
        assert_eq!(
            format(2f64.powi(-25)).as_deref(),
            Some("2.9802322387695312e-8")
        );
    }

    #[test]
    fn the_json_number_grammar_is_exact() {
        for good in [
            "0", "-0", "1", "10", "1.5", "1e5", "1E+5", "1e-05", "-12.50e3",
        ] {
            assert!(is_json_number(good.as_bytes()), "{good}");
        }
        for bad in [
            "", "-", "01", "1.", ".5", "+1", "1e", "1e+", "0x10", "1.5.", "NaN",
        ] {
            assert!(!is_json_number(bad.as_bytes()), "{bad}");
        }
    }
}
