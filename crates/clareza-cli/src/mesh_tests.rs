use super::*;
use clareza_model::{Property, PropertySet};

fn qto(props: &[(&str, &str)]) -> PropertySet {
    PropertySet {
        id: 1,
        name: "Qto".into(),
        from_type: false,
        properties: props
            .iter()
            .map(|(n, v)| Property {
                name: (*n).into(),
                value: (*v).into(),
                number: v.parse().ok(),
                unit: None,
                children: Vec::new(),
            })
            .collect(),
    }
}

#[test]
fn volume_prefers_net_in_any_order() {
    let gross_first = [qto(&[("GrossVolume", "10"), ("NetVolume", "8")])];
    let net_first = [qto(&[("NetVolume", "8"), ("GrossVolume", "10")])];
    assert_eq!(preferred_volume(&gross_first), Some(8.0));
    assert_eq!(preferred_volume(&net_first), Some(8.0));
    let only_gross = [qto(&[("GrossVolume", "10")])];
    assert_eq!(preferred_volume(&only_gross), Some(10.0));
    assert_eq!(preferred_volume(&[]), None);
}
