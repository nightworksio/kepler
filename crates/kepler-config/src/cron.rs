//! The check of a cron expression, as a GitHub Actions `schedule` reads
//! one: five fields, each a `*`, a value, a range or a list of them, with an
//! optional `/step`. Months and days of the week may be named (`JAN`,
//! `MON`), in any case.

/// One field: its name, its least and greatest value and its names.
struct Field {
    name: &'static str,
    least: u32,
    most: u32,
    names: &'static [&'static str],
}

const MONTHS: &[&str] = &[
    "jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec",
];
const DAYS: &[&str] = &["sun", "mon", "tue", "wed", "thu", "fri", "sat"];

const FIELDS: [Field; 5] = [
    Field {
        name: "minute",
        least: 0,
        most: 59,
        names: &[],
    },
    Field {
        name: "hour",
        least: 0,
        most: 23,
        names: &[],
    },
    Field {
        name: "day of the month",
        least: 1,
        most: 31,
        names: &[],
    },
    Field {
        name: "month",
        least: 1,
        most: 12,
        names: MONTHS,
    },
    Field {
        name: "day of the week",
        least: 0,
        most: 7,
        names: DAYS,
    },
];

/// Whether `text` is a cron expression; the error says what is wrong.
pub(crate) fn check(text: &str) -> Result<(), String> {
    let parts: Vec<&str> = text.split_whitespace().collect();
    if parts.len() != FIELDS.len() {
        return Err(format!(
            "a schedule has five fields (minute, hour, day of the month, month and day of the week), and this has {}",
            parts.len()
        ));
    }
    for (part, field) in parts.into_iter().zip(FIELDS.iter()) {
        for item in part.split(',') {
            item_of(item, field).map_err(|why| format!("the {} `{part}` {why}", field.name))?;
        }
    }
    Ok(())
}

/// One item of a list: `*`, `v` or `a-b`, then an optional `/step`.
fn item_of(item: &str, field: &Field) -> Result<(), String> {
    let (base, step) = match item.split_once('/') {
        Some((base, step)) => (base, Some(step)),
        None => (item, None),
    };
    if let Some(step) = step {
        match step.parse::<u32>() {
            Ok(step) if step >= 1 => {}
            _ => {
                return Err(format!(
                    "has the step `{step}`, which is not a whole number of at least 1"
                ));
            }
        }
    }
    if base == "*" {
        return Ok(());
    }
    let (from, to) = match base.split_once('-') {
        Some((from, to)) => (value_of(from, field)?, Some(value_of(to, field)?)),
        None => (value_of(base, field)?, None),
    };
    if to.is_some_and(|to| to < from) {
        return Err(format!("has the range `{base}`, which runs backwards"));
    }
    Ok(())
}

fn value_of(text: &str, field: &Field) -> Result<u32, String> {
    let named = field
        .names
        .iter()
        .position(|name| name.eq_ignore_ascii_case(text))
        .and_then(|at| u32::try_from(at).ok())
        .map(|at| at + field.least);
    let value = named.or_else(|| {
        text.bytes()
            .all(|byte| byte.is_ascii_digit())
            .then(|| text.parse().ok())
            .flatten()
    });
    match value {
        Some(value) if (field.least..=field.most).contains(&value) => Ok(value),
        _ => Err(format!(
            "holds `{text}`, which is not from {} to {}",
            field.least, field.most
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_schedule_is_five_fields_of_values_ranges_lists_and_steps() {
        for good in [
            "0 5 * * *",
            "*/15 * * * *",
            "0 0 1 JAN,jul *",
            "30 6-18/2 * * MON-FRI",
            "0 0 * * 7",
            "0,30 */2 1-15 * 0",
        ] {
            assert_eq!(check(good), Ok(()), "{good}");
        }
    }

    #[test]
    fn a_wrong_schedule_says_which_field_is_wrong() {
        for (bad, why) in [
            ("0 5 * *", "five fields"),
            ("0 5 * * * *", "and this has 6"),
            (
                "60 5 * * *",
                "the minute `60` holds `60`, which is not from 0 to 59",
            ),
            ("0 24 * * *", "the hour"),
            ("0 5 0 * *", "the day of the month"),
            ("0 5 * 13 *", "the month"),
            ("0 5 * * 8", "the day of the week"),
            ("0 5 * * FUN", "the day of the week"),
            ("*/0 5 * * *", "the step `0`"),
            ("0 18-6 * * *", "runs backwards"),
            ("0 5 * * ,", "the day of the week"),
            ("@daily", "five fields"),
        ] {
            let refused = check(bad).unwrap_err();
            assert!(refused.contains(why), "{bad}: {refused}");
        }
    }
}
