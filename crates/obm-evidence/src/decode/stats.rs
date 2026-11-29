//! Value statistics (specification section 9).

use super::{Ctx, Histogram, Kind, MAX_COUNT, Obj, int, int_as, join, real, timestamp, wrong_type};
use crate::error::{Error, Rule};
use crate::json::Value;
use crate::model::{Flagged, HistogramEntry, Stats};
use crate::syntax::Timestamp;

fn count(o: &mut Obj, key: &str) -> Result<Option<u64>, Error> {
    let path = o.path(key);
    o.take(key)
        .map(|value| int(value, &path, 0, MAX_COUNT))
        .transpose()
}

fn req_count(o: &mut Obj, key: &str) -> Result<u64, Error> {
    let path = o.path(key);
    int(o.req(key)?, &path, 0, MAX_COUNT)
}

fn time(o: &mut Obj, key: &str) -> Result<Option<Timestamp>, Error> {
    let path = o.path(key);
    o.take(key).map(|value| timestamp(value, &path)).transpose()
}

fn number(o: &mut Obj, key: &str) -> Result<Option<f64>, Error> {
    let path = o.path(key);
    o.take(key).map(|value| real(value, &path)).transpose()
}

fn rule(rule: Rule, key: &str, detail: &str) -> Error {
    Error::new(rule, join("stats", key), detail.to_owned())
}

/// Reads `stats` and checks rules 26, 28 and 29 within it.
pub(crate) fn stats(value: Value, ctx: Ctx) -> Result<Stats, Error> {
    let mut o = Obj::new(value, "stats")?;
    let window_start = timestamp(o.req("window_start")?, &o.path("window_start"))?;
    let window_end = timestamp(o.req("window_end")?, &o.path("window_end"))?;
    let total = req_count(&mut o, "count")?;
    let failed = req_count(&mut o, "failed")?;
    let non_numeric = req_count(&mut o, "non_numeric")?;
    let first = time(&mut o, "first")?;
    let last = time(&mut o, "last")?;
    let changes = count(&mut o, "changes")?;
    let min = number(&mut o, "min")?;
    let max = number(&mut o, "max")?;
    let mean = number(&mut o, "mean")?;
    let distinct = count(&mut o, "distinct")?;
    let histogram = match o.take("histogram") {
        None => None,
        Some(Value::Array(items)) => Some(
            items
                .into_iter()
                .enumerate()
                .map(|(index, item)| entry(item, &join("stats.histogram", &index.to_string()), ctx))
                .collect::<Result<Vec<_>, _>>()?,
        ),
        Some(other) => return Err(wrong_type("stats.histogram", "an array", &other)),
    };
    let flagged = o
        .take("flagged")
        .map(|value| flags(value, ctx))
        .transpose()?;
    let stats = Stats {
        window_start,
        window_end,
        count: total,
        failed,
        non_numeric,
        first,
        last,
        changes,
        min,
        max,
        mean,
        distinct,
        histogram,
        flagged,
        extra: o.finish(ctx.lenient)?,
    };
    check(&stats, ctx)?;
    Ok(stats)
}

fn entry(value: Value, path: &str, ctx: Ctx) -> Result<HistogramEntry, Error> {
    let mut o = Obj::new(value, path)?;
    let count = req_count(&mut o, "count")?;
    let state = int_as(o.req("state")?, &o.path("state"), 0, 4_294_967_295)?;
    Ok(HistogramEntry {
        state,
        count,
        extra: o.finish(ctx.lenient)?,
    })
}

fn flags(value: Value, ctx: Ctx) -> Result<Flagged, Error> {
    let mut o = Obj::new(value, "stats.flagged")?;
    Ok(Flagged {
        in_alarm: req_count(&mut o, "in_alarm")?,
        fault: req_count(&mut o, "fault")?,
        overridden: req_count(&mut o, "overridden")?,
        out_of_service: req_count(&mut o, "out_of_service")?,
        extra: o.finish(ctx.lenient)?,
    })
}

fn present_when(present: bool, condition: bool, key: &str, when: &str) -> Result<(), Error> {
    if present == condition {
        Ok(())
    } else if condition {
        Err(rule(Rule::Stats, key, &format!("required when {when}")))
    } else {
        Err(rule(Rule::Stats, key, &format!("present only when {when}")))
    }
}

/// The largest state number.
const MAX_STATE: f64 = 4_294_967_295.0;

/// Rules 26, 28 and 29 inside `stats`, in that order.
fn check(s: &Stats, ctx: Ctx) -> Result<(), Error> {
    let histogram = ctx.histogram;
    // Rule 26: the window and the sample times.
    if s.window_start > s.window_end {
        return Err(rule(
            Rule::TimeOrder,
            "window_end",
            "the window ends before it starts",
        ));
    }
    // Each pair on its own, so that one time present is still checked.
    if s.first
        .as_ref()
        .is_some_and(|first| first < &s.window_start)
    {
        return Err(rule(
            Rule::TimeOrder,
            "first",
            "the first sample is before the window starts",
        ));
    }
    if let (Some(first), Some(last)) = (&s.first, &s.last)
        && first > last
    {
        return Err(rule(
            Rule::TimeOrder,
            "last",
            "the last sample is before the first",
        ));
    }
    if s.last.as_ref().is_some_and(|last| last > &s.window_end) {
        return Err(rule(
            Rule::TimeOrder,
            "last",
            "the last sample is after the window ends",
        ));
    }
    // Rule 28.
    if s.non_numeric > s.count {
        return Err(rule(Rule::Stats, "non_numeric", "more than count"));
    }
    let sampled = s.count >= 1;
    let numeric = s.count - s.non_numeric;
    present_when(s.first.is_some(), sampled, "first", "count is at least 1")?;
    present_when(s.last.is_some(), sampled, "last", "count is at least 1")?;
    present_when(
        s.changes.is_some(),
        sampled,
        "changes",
        "count is at least 1",
    )?;
    let some_numeric = numeric >= 1;
    let when = "there is a numeric sample";
    present_when(s.min.is_some(), some_numeric, "min", when)?;
    present_when(s.max.is_some(), some_numeric, "max", when)?;
    present_when(s.mean.is_some(), some_numeric, "mean", when)?;
    present_when(s.distinct.is_some(), some_numeric, "distinct", when)?;
    if s.changes
        .is_some_and(|changes| changes > s.count.saturating_sub(1))
    {
        return Err(rule(Rule::Stats, "changes", "more than count − 1"));
    }
    if s.distinct
        .is_some_and(|distinct| distinct < 1 || distinct > numeric)
    {
        return Err(rule(
            Rule::Stats,
            "distinct",
            "outside 1 to the numeric samples",
        ));
    }
    if let Some(changes) = s.changes {
        // Each value after the first needs a change to reach it, and
        // non-numeric samples count as at least one more value.
        let values = s.distinct.unwrap_or(0) + u64::from(s.non_numeric > 0);
        if changes < values.saturating_sub(1) {
            return Err(rule(
                Rule::Stats,
                "changes",
                "fewer changes than the values seen require",
            ));
        }
    }
    if let (Some(min), Some(max)) = (s.min, s.max) {
        if min > max {
            return Err(rule(Rule::Stats, "max", "less than min"));
        }
        if s.distinct == Some(1) && min < max {
            return Err(rule(
                Rule::Stats,
                "distinct",
                "one value, but min is less than max",
            ));
        }
        let whole = |value: f64| value.fract() == 0.0 && (0.0..=MAX_STATE).contains(&value);
        if histogram == Histogram::Required && !(whole(min) && whole(max)) {
            return Err(rule(
                Rule::Stats,
                "min",
                "on a discrete point a sample that is not a state number is non-numeric",
            ));
        }
    }
    if let (Some(min), Some(max), Some(mean)) = (s.min, s.max, s.mean)
        && (mean < min || mean > max)
    {
        return Err(rule(Rule::Stats, "mean", "outside min to max"));
    }
    if let Some(flagged) = &s.flagged {
        if ctx.kind == Kind::Modbus {
            return Err(rule(
                Rule::Stats,
                "flagged",
                "status flags are BACnet's; a Modbus point has none",
            ));
        }
        let counts = [
            flagged.in_alarm,
            flagged.fault,
            flagged.overridden,
            flagged.out_of_service,
        ];
        if counts.iter().any(|flag| *flag > s.count) {
            return Err(rule(
                Rule::Stats,
                "flagged",
                "a flag count is more than count",
            ));
        }
    }
    // Rule 29.
    match (&s.histogram, histogram) {
        (Some(_), Histogram::Forbidden) => Err(rule(
            Rule::Histogram,
            "histogram",
            "this point never has a histogram",
        )),
        (Some(entries), _) => check_histogram(entries, s, numeric),
        (None, Histogram::Required)
            if numeric >= 1 && s.distinct.is_some_and(|distinct| distinct <= 256) =>
        {
            Err(rule(
                Rule::Histogram,
                "histogram",
                "a discrete point with at most 256 states sampled needs a histogram",
            ))
        }
        (None, _) => Ok(()),
    }
}

/// Rule 29 for a histogram that is present.
fn check_histogram(histogram: &[HistogramEntry], s: &Stats, numeric: u64) -> Result<(), Error> {
    let fail = |detail: &str| Err(rule(Rule::Histogram, "histogram", detail));
    if histogram.is_empty() || numeric == 0 {
        return fail("a histogram needs numeric samples and at least one entry");
    }
    if histogram.iter().any(|entry| entry.count == 0) {
        return fail("an entry has a count of 0");
    }
    if histogram
        .windows(2)
        .any(|pair| pair[0].state >= pair[1].state)
    {
        return fail("states are not in strictly ascending order");
    }
    let sum = histogram
        .iter()
        .try_fold(0u64, |sum, entry| sum.checked_add(entry.count));
    if sum != Some(numeric) {
        return fail("the counts do not add up to the numeric samples");
    }
    if s.distinct != u64::try_from(histogram.len()).ok() {
        return fail("the number of entries is not distinct");
    }
    let lowest = histogram.first().map(|entry| f64::from(entry.state));
    let highest = histogram.last().map(|entry| f64::from(entry.state));
    if lowest != s.min || highest != s.max {
        return fail("the first and last states are not min and max");
    }
    Ok(())
}

/// Rule 26 between the statistics and the record's own times.
pub(crate) fn check_against_record(
    s: &Stats,
    first_seen: &Timestamp,
    last_seen: &Timestamp,
) -> Result<(), Error> {
    if s.first.as_ref().is_some_and(|first| first < first_seen) {
        return Err(rule(
            Rule::TimeOrder,
            "first",
            "the first sample is before first_seen",
        ));
    }
    if s.last.as_ref().is_some_and(|last| last > last_seen) {
        return Err(rule(
            Rule::TimeOrder,
            "last",
            "the last sample is after last_seen",
        ));
    }
    Ok(())
}
