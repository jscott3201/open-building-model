//! Readings (specification section 6.4).

use super::{Ctx, Kind, MAX_COUNT, Obj, int, int_as, set_value, string};
use crate::error::{Error, Rule};
use crate::json::Value;
use crate::model::{Basis, Failure, Outcome, Reading, Reason};

/// The BACnet error class `property`.
const CLASS_PROPERTY: u16 = 2;
/// The BACnet error code `unknown-property`.
const CODE_UNKNOWN_PROPERTY: u16 = 32;

fn shape(path: &str, detail: &str) -> Error {
    Error::new(Rule::ReadingShape, path, detail.to_owned())
}

/// Reads a reading whose offered value is read by `value_of`.
///
/// The order is the specification's: each member in the order status,
/// value, basis, reason, class, code, length (rules 15, 16, 18 to 24); then
/// members this version does not define (17); then the rules between the
/// members and the source kind (25).
pub(crate) fn reading<T>(
    value: Value,
    path: &str,
    ctx: Ctx,
    value_of: impl FnOnce(Value, &str) -> Result<T, Error>,
) -> Result<Reading<T>, Error> {
    let mut o = Obj::new(value, path)?;
    let status_path = o.path("status");
    let status = string(o.req("status")?, &status_path)?;
    if !matches!(
        status.as_str(),
        "offered" | "not_offered" | "failed" | "withheld"
    ) {
        return Err(Error::new(
            Rule::UnknownValue,
            status_path,
            "status is offered, not_offered, failed or withheld",
        ));
    }
    let value_path = o.path("value");
    let offered = o
        .take("value")
        .map(|value| value_of(value, &value_path))
        .transpose()?;
    let basis_path = o.path("basis");
    let basis = o
        .take("basis")
        .map(|value| {
            set_value(
                value,
                &basis_path,
                ctx,
                &[
                    ("device_identification", Basis::DeviceIdentification),
                    ("property_list", Basis::PropertyList),
                    ("register_map", Basis::RegisterMap),
                    ("source", Basis::Source),
                    ("unknown_property", Basis::UnknownProperty),
                ],
                Some(Basis::Unrecognized),
            )
        })
        .transpose()?;
    let reason_path = o.path("reason");
    let reason = o
        .take("reason")
        .map(|value| {
            set_value(
                value,
                &reason_path,
                ctx,
                &[
                    ("abort", Reason::Abort),
                    ("error", Reason::Error),
                    ("other", Reason::Other),
                    ("reject", Reason::Reject),
                    ("timeout", Reason::Timeout),
                    ("too_long", Reason::TooLong),
                    ("undecodable", Reason::Undecodable),
                    ("unexpected_type", Reason::UnexpectedType),
                ],
                Some(Reason::Unrecognized),
            )
        })
        .transpose()?;
    let class_path = o.path("class");
    let class = o
        .take("class")
        .map(|value| int_as::<u16>(value, &class_path, 0, 65535))
        .transpose()?;
    let code_path = o.path("code");
    let code = o
        .take("code")
        .map(|value| int_as::<u16>(value, &code_path, 0, 65535))
        .transpose()?;
    let length_path = o.path("length");
    let length = o
        .take("length")
        .map(|value| int(value, &length_path, 0, MAX_COUNT))
        .transpose()?;
    let extra = o.finish(ctx.lenient)?;

    let failure_members = reason.is_some() || class.is_some() || code.is_some() || length.is_some();
    let outcome = match status.as_str() {
        "offered" => {
            if basis.is_some() || failure_members {
                return Err(shape(path, "an offered reading has only `value`"));
            }
            Outcome::Offered(
                offered.ok_or_else(|| shape(path, "an offered reading needs `value`"))?,
            )
        }
        "not_offered" => {
            if offered.is_some() || failure_members {
                return Err(shape(path, "a not_offered reading has only `basis`"));
            }
            let basis = basis.ok_or_else(|| shape(path, "a not_offered reading needs `basis`"))?;
            check_basis(&basis, path, ctx.kind)?;
            Outcome::NotOffered(basis)
        }
        "withheld" => {
            if offered.is_some() || basis.is_some() || failure_members {
                return Err(shape(path, "a withheld reading has only `status`"));
            }
            Outcome::Withheld
        }
        _ => {
            if offered.is_some() || basis.is_some() {
                return Err(shape(path, "a failed reading has no `value` or `basis`"));
            }
            let failure = Failure {
                reason: reason.ok_or_else(|| shape(path, "a failed reading needs `reason`"))?,
                class,
                code,
                length,
            };
            check_failure(&failure, path, ctx.kind)?;
            Outcome::Failed(failure)
        }
    };
    Ok(Reading { outcome, extra })
}

/// Checks which of `class`, `code` and `length` a failure may and must
/// carry.
fn check_failure(failure: &Failure, path: &str, kind: Kind) -> Result<(), Error> {
    if kind == Kind::Bacnet
        && failure.class == Some(CLASS_PROPERTY)
        && failure.code == Some(CODE_UNKNOWN_PROPERTY)
    {
        return Err(shape(
            path,
            "unknown-property is recorded as not_offered, not as a failure",
        ));
    }
    if let Reason::Unrecognized(_) = failure.reason {
        return Ok(());
    }
    if matches!(failure.reason, Reason::Reject | Reason::Abort) && kind == Kind::Modbus {
        return Err(shape(path, "reject and abort are BACnet reasons"));
    }
    if failure.class.is_some() && failure.reason != Reason::Error {
        return Err(shape(path, "`class` is only for reason `error`"));
    }
    if failure.length.is_some() && failure.reason != Reason::TooLong {
        return Err(shape(path, "`length` is only for reason `too_long`"));
    }
    let takes_code = matches!(
        failure.reason,
        Reason::Error | Reason::Reject | Reason::Abort
    );
    if failure.code.is_some() && !takes_code {
        return Err(shape(
            path,
            "`code` is only for reasons error, reject and abort",
        ));
    }
    let needs_code = match failure.reason {
        Reason::Reject | Reason::Abort => true,
        Reason::Error => kind != Kind::Other,
        _ => false,
    };
    if needs_code && failure.code.is_none() {
        return Err(shape(path, "this failure needs `code`"));
    }
    if failure.reason == Reason::Error {
        match kind {
            Kind::Bacnet if failure.class.is_none() => {
                return Err(shape(path, "a BACnet error needs `class`"));
            }
            Kind::Modbus if failure.class.is_some() => {
                return Err(shape(path, "a Modbus error has no `class`"));
            }
            _ => {}
        }
    }
    Ok(())
}

/// Rule 25: a basis must fit the source kind. Any basis fits a kind this
/// version gives no meaning to.
fn check_basis(basis: &Basis, path: &str, kind: Kind) -> Result<(), Error> {
    if kind == Kind::Other {
        return Ok(());
    }
    let fits = match basis {
        Basis::UnknownProperty | Basis::PropertyList => kind == Kind::Bacnet,
        Basis::RegisterMap | Basis::DeviceIdentification => kind == Kind::Modbus,
        Basis::Source => false,
        _ => true,
    };
    if fits {
        Ok(())
    } else {
        Err(shape(path, "this basis does not fit the source kind"))
    }
}
