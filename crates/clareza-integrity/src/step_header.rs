//! STEP syntax (ISO 10303-21) and HEADER section check.

use clareza_i18n::t;
use clareza_model::IfcModel;
use clareza_step::{Severity as StepSeverity, Value};

use crate::{Category, Finding, Severity};

pub fn check(model: &IfcModel, out: &mut Vec<Finding>) {
    let step = model.step();

    // 1. Diagnostics from the STEP lexer/indexer.
    for d in step.diagnostics() {
        out.push(Finding {
            severity: match d.severity {
                StepSeverity::Error => Severity::Error,
                StepSeverity::Warning => Severity::Warning,
            },
            category: Category::StepHeader,
            code: "STEP_SYNTAX",
            entity: None,
            class: None,
            rule: None,
            line: Some(d.line),
            message: d.kind.to_string(),
        });
    }

    // 2. Syntax errors in the arguments of specific instances.
    for (id, err) in model.parse_errors() {
        let class = model.entity(*id).map(|e| e.class().to_owned());
        out.push(Finding {
            severity: Severity::Error,
            category: Category::StepHeader,
            code: "STEP_ARGS",
            entity: Some(*id),
            class,
            rule: None,
            line: Some(err.line),
            message: t!("integrity-syntax", why = err.kind),
        });
    }

    // 3. Required HEADER structure (ISO 10303-21: FILE_DESCRIPTION, FILE_NAME,
    //    FILE_SCHEMA).
    let required = ["FILE_DESCRIPTION", "FILE_NAME", "FILE_SCHEMA"];
    let header_names: Vec<String> = step
        .header()
        .iter()
        .map(|h| h.name.to_ascii_uppercase())
        .collect();

    for req in required {
        let count = header_names.iter().filter(|n| n.as_str() == req).count();
        if count == 0 {
            out.push(Finding {
                severity: Severity::Error,
                category: Category::StepHeader,
                code: "HEADER_MISSING",
                entity: None,
                class: None,
                rule: Some(req.to_owned()),
                line: None,
                message: t!("integrity-header-missing", req = req),
            });
        } else if count > 1 {
            out.push(Finding {
                severity: Severity::Warning,
                category: Category::StepHeader,
                code: "HEADER_DUPLICATE",
                entity: None,
                class: None,
                rule: Some(req.to_owned()),
                line: None,
                message: t!("integrity-header-repeated", req = req, count = count),
            });
        }
    }

    // Checks the canonical order in the HEADER (FILE_DESCRIPTION < FILE_NAME <
    // FILE_SCHEMA).
    let pos = |name: &str| header_names.iter().position(|n| n == name);
    if let (Some(a), Some(b), Some(c)) = (
        pos("FILE_DESCRIPTION"),
        pos("FILE_NAME"),
        pos("FILE_SCHEMA"),
    ) && !(a < b && b < c)
    {
        out.push(Finding {
            severity: Severity::Warning,
            category: Category::StepHeader,
            code: "HEADER_ORDER",
            entity: None,
            class: None,
            rule: None,
            line: None,
            message: t!("integrity-header-order").into(),
        });
    }

    // Validation of the FILE_DESCRIPTION arguments.
    if let Some(args) = step.header_args("FILE_DESCRIPTION") {
        if args.len() != 2 {
            out.push(header_err(
                "FILE_DESCRIPTION",
                t!("integrity-header-args", want = 2, n = args.len()),
            ));
        } else {
            if !matches!(&args[0], Value::List(l) if !l.is_empty() && l.iter().all(|v| v.as_str().is_some()))
            {
                out.push(header_warn(
                    "FILE_DESCRIPTION",
                    t!("integrity-header-description"),
                ));
            }
            if args[1].as_str().is_none_or(str::is_empty) {
                out.push(header_warn(
                    "FILE_DESCRIPTION",
                    t!("integrity-header-level"),
                ));
            }
        }
    }

    // Validation of the FILE_NAME arguments (7 fields).
    if let Some(args) = step.header_args("FILE_NAME") {
        if args.len() != 7 {
            out.push(header_err(
                "FILE_NAME",
                t!("integrity-header-args", want = 7, n = args.len()),
            ));
        } else {
            if let Some(ts) = args[1].as_str()
                && !ts.is_empty()
                && !looks_like_iso_timestamp(ts)
            {
                out.push(header_warn(
                    "FILE_NAME",
                    t!("integrity-header-time", ts = ts),
                ));
            }
            if !matches!(args[2], Value::List(_)) {
                out.push(header_err(
                    "FILE_NAME",
                    t!("integrity-header-author").into(),
                ));
            }
            if !matches!(args[3], Value::List(_)) {
                out.push(header_err(
                    "FILE_NAME",
                    t!("integrity-header-organization").into(),
                ));
            }
        }
    }

    // Validation of the FILE_SCHEMA arguments.
    if let Some(args) = step.header_args("FILE_SCHEMA") {
        if args.len() != 1 {
            out.push(header_err(
                "FILE_SCHEMA",
                t!("integrity-header-args", want = 1, n = args.len()),
            ));
        } else if !matches!(&args[0], Value::List(l) if !l.is_empty()) {
            out.push(header_err(
                "FILE_SCHEMA",
                t!("integrity-header-schema").into(),
            ));
        }
    }
}

fn header_err(rule: &str, message: String) -> Finding {
    Finding {
        severity: Severity::Error,
        category: Category::StepHeader,
        code: "HEADER_INVALID",
        entity: None,
        class: None,
        rule: Some(rule.to_owned()),
        line: None,
        message: format!("{rule}: {message}"),
    }
}

fn header_warn(rule: &str, message: impl Into<String>) -> Finding {
    Finding {
        severity: Severity::Warning,
        category: Category::StepHeader,
        code: "HEADER_INVALID",
        entity: None,
        class: None,
        rule: Some(rule.to_owned()),
        line: None,
        message: format!("{rule}: {}", message.into()),
    }
}

/// Accepts `YYYY-MM-DDTHH:MM:SS...` or `YYYY-MM-DD` (ISO 8601).
fn looks_like_iso_timestamp(s: &str) -> bool {
    let b = s.as_bytes();
    if b.len() < 10 {
        return false;
    }
    b[0..4].iter().all(u8::is_ascii_digit)
        && b[4] == b'-'
        && b[5..7].iter().all(u8::is_ascii_digit)
        && b[7] == b'-'
        && b[8..10].iter().all(u8::is_ascii_digit)
}
