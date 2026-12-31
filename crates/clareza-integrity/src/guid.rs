//! `GlobalId` (IfcGloballyUniqueId) check:
//! - official 22-character IFC base64 format (`0-9A-Za-z_$`), with the first
//!   character in `'0'..='3'` (128 bits = 2 + 21 × 6);
//! - detection of duplicate `GlobalId` among `IfcRoot` instances.

use clareza_i18n::t;
use std::collections::HashMap;

use clareza_model::{EntityId, IfcModel};

use crate::{Category, Finding, Severity};

/// Checks whether `s` is a valid `IfcGloballyUniqueId` (22 IFC base64 chars,
/// first digit `0`..`3`).
pub fn is_valid_ifc_guid(s: &str) -> bool {
    let bytes = s.as_bytes();
    if bytes.len() != 22 {
        return false;
    }
    if !matches!(bytes[0], b'0'..=b'3') {
        return false;
    }
    bytes.iter().all(|&b| {
        b.is_ascii_digit()
            || b.is_ascii_uppercase()
            || b.is_ascii_lowercase()
            || b == b'_'
            || b == b'$'
    })
}

pub fn check(model: &IfcModel, out: &mut Vec<Finding>) {
    let mut seen: HashMap<String, Vec<(EntityId, String)>> = HashMap::new();

    for e in model.instances_of("IfcRoot", true) {
        let Some(guid) = e.guid() else {
            // A missing required attribute is already reported by schema_check.
            continue;
        };
        if !is_valid_ifc_guid(&guid) {
            out.push(Finding {
                severity: Severity::Error,
                category: Category::GlobalId,
                code: "INVALID_GUID",
                entity: Some(e.id()),
                class: Some(e.class().to_owned()),
                rule: Some("GlobalId".into()),
                line: None,
                message: t!("integrity-guid-bad", guid = guid),
            });
        }
        seen.entry(guid)
            .or_default()
            .push((e.id(), e.class().to_owned()));
    }

    for (guid, owners) in seen {
        if owners.len() < 2 {
            continue;
        }
        let ids: Vec<String> = owners.iter().map(|(id, _)| format!("#{id}")).collect();
        let list = ids.join(", ");
        for (id, class) in owners {
            out.push(Finding {
                severity: Severity::Error,
                category: Category::GlobalId,
                code: "DUPLICATE_GUID",
                entity: Some(id),
                class: Some(class),
                rule: Some("GlobalId".into()),
                line: None,
                message: t!("integrity-guid-repeated", guid = guid, list = list),
            });
        }
    }
}
