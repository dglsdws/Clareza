//! Where a model says it is: georeference, location of the site and true north,
//! each with the entity that says it.

use clareza_edit::{Coordinates, PropScalar};
use clareza_federation::ModelSurvey;
use clareza_federation::georef::read_site_elevation;
use clareza_i18n::t;
use clareza_model::{EntityId, IfcModel, display, number, parse_number, short_number};
use glam::DVec3;
use serde_json::{Map, Value, json};

/// What each value is called in the tools.
pub const KEYS: [&str; 10] = [
    "crs",
    "eastings",
    "northings",
    "height",
    "rotation",
    "scale",
    "latitude",
    "longitude",
    "elevation",
    "true_north",
];

#[derive(Debug, Clone, PartialEq)]
pub enum Said {
    Text(String),
    /// Meters or degrees.
    Number(f64),
}

/// One value, also when the file does not have it.
#[derive(Debug, Clone, PartialEq)]
pub struct Fact {
    /// One of [`KEYS`].
    pub key: &'static str,
    pub said: Option<Said>,
    /// Class (or property set) and number of what says it.
    pub from: Option<(&'static str, EntityId)>,
}

/// Everything the model declares, in the order of [`KEYS`].
pub fn facts(model: &IfcModel, survey: &ModelSurvey) -> Vec<Fact> {
    let said = |v: f64| Some(Said::Number(v));
    let map = survey.map.as_ref();
    let of_map = |v: Option<Said>| (v, map.map(|m| (m.source, m.id)));
    let site = (model.instances_of("IfcSite", true).first()).map(|s| ("IfcSite", s.id()));
    let place = survey.site;
    let north = survey.true_north;
    let context = north.map(|n| ("IfcGeometricRepresentationContext", n.id));
    KEYS.into_iter()
        .map(|key| {
            let (value, from) = match key {
                "crs" => of_map(map.and_then(|m| m.crs.clone()).map(Said::Text)),
                "eastings" => of_map(map.and_then(|m| said(m.eastings))),
                "northings" => of_map(map.and_then(|m| said(m.northings))),
                "height" => of_map(map.and_then(|m| said(m.height))),
                "rotation" => of_map(map.and_then(|m| said(m.rotation.to_degrees()))),
                "scale" => of_map(map.and_then(|m| said(m.extra_scale))),
                "latitude" => (place.and_then(|p| said(p.latitude)), site),
                "longitude" => (place.and_then(|p| said(p.longitude)), site),
                "elevation" => (read_site_elevation(model).and_then(said), site),
                _ => (north.and_then(|n| said(n.angle.to_degrees())), context),
            };
            let from = from.filter(|_| value.is_some());
            Fact {
                key,
                said: value,
                from,
            }
        })
        .collect()
}

impl Fact {
    pub fn label(&self) -> &'static str {
        match self.key {
            "crs" => t!("coord-crs"),
            "eastings" => t!("coord-eastings"),
            "northings" => t!("coord-northings"),
            "height" => t!("coord-height"),
            "rotation" => t!("coord-rotation"),
            "scale" => t!("coord-scale"),
            "latitude" => t!("coord-latitude"),
            "longitude" => t!("coord-longitude"),
            "elevation" => t!("coord-elevation"),
            _ => t!("coord-true-north"),
        }
    }

    /// How to read the value.
    pub fn about(&self) -> &'static str {
        match self.key {
            "crs" => t!("coord-crs-about"),
            "eastings" | "northings" | "height" => t!("coord-map-about"),
            "rotation" => t!("coord-rotation-about"),
            "scale" => t!("coord-scale-about"),
            "latitude" | "longitude" => t!("coord-site-about"),
            "elevation" => t!("coord-elevation-about"),
            _ => t!("coord-true-north-about"),
        }
    }

    fn unit(&self) -> &'static str {
        match self.key {
            "crs" | "scale" => "",
            "eastings" | "northings" | "height" | "elevation" => "m",
            _ => "°",
        }
    }

    /// The value, to read. Empty: the file does not have it.
    pub fn shown(&self) -> String {
        match (&self.said, self.unit()) {
            (None, _) => String::new(),
            (Some(Said::Text(s)), _) => s.clone(),
            (Some(Said::Number(v)), "m") => display::metres(*v),
            (Some(Said::Number(v)), unit) => format!("{}{unit}", short_number(*v, 8)),
        }
    }

    /// `IfcMapConversion #12`
    pub fn source(&self) -> Option<String> {
        self.from.map(|(class, id)| format!("{class} #{id}"))
    }

    /// What someone typed in place of [`Self::shown`]. Empty clears.
    pub fn typed(&self, text: &str) -> Result<PropScalar, String> {
        let text = text.trim();
        if text.is_empty() {
            return Ok(PropScalar::Null);
        }
        let read = match self.unit() {
            _ if self.key == "crs" => return Ok(PropScalar::String(text.to_owned())),
            "m" => display::typed_length(text, "m"),
            unit => parse_number(text.trim_end_matches(unit)),
        };
        read.map(PropScalar::Real)
            .ok_or_else(|| t!("coord-not-number", name = self.label(), text = text))
    }
}

/// The change these values ask for, by the names in [`KEYS`].
pub fn change(values: &[(String, PropScalar)]) -> Result<Coordinates, String> {
    let mut out = Coordinates::default();
    for (key, value) in values {
        let number = match value {
            PropScalar::Real(v) => Some(*v),
            PropScalar::Integer(i) => Some(*i as f64),
            PropScalar::Null => None,
            PropScalar::String(s) if key != "crs" => {
                let read = parse_number(s);
                Some(read.ok_or_else(|| t!("coord-not-number", name = key, text = s))?)
            }
            _ => None,
        };
        let needed = || number.ok_or_else(|| t!("coord-needs-value", name = key));
        match &**key {
            "crs" => match value {
                PropScalar::String(s) => out.crs = Some(s.clone()),
                _ => return Err(t!("coord-needs-value", name = key)),
            },
            "eastings" => out.eastings = Some(needed()?),
            "northings" => out.northings = Some(needed()?),
            "height" => out.height = Some(needed()?),
            "rotation" => out.rotation = Some(needed()?),
            "scale" => out.scale = Some(needed()?),
            "latitude" => out.latitude = Some(number),
            "longitude" => out.longitude = Some(number),
            "elevation" => out.elevation = Some(number),
            "true_north" => out.true_north = Some(number),
            _ => return Err(t!("coord-unknown", name = key, names = KEYS.join(", "))),
        }
    }
    Ok(out)
}

/// A point of a model, in the coordinates of its file and on the map (m).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Place {
    /// With the position adjustment, and without the alignment by georeference.
    pub file: DVec3,
    /// Easting, northing and height, of a georeferenced model.
    pub map: Option<DVec3>,
}

impl Place {
    /// The two together, by `f`, in each of the systems.
    pub fn with(self, other: Self, f: fn(DVec3, DVec3) -> DVec3) -> Self {
        Self {
            file: f(self.file, other.file),
            map: self.map.zip(other.map).map(|(a, b)| f(a, b)),
        }
    }

    /// `X = 1.000 m · Y = …`, and the same of the map, with the numbers to copy.
    pub fn lines(&self) -> Vec<(String, String)> {
        let line = |names: [&str; 3], p: DVec3| {
            let shown = p.to_array().map(display::metres);
            let text = [0, 1, 2].map(|i| format!("{} = {}", names[i], shown[i]));
            (text.join(" · "), numbers(p))
        };
        let map = [
            t!("coord-eastings"),
            t!("coord-northings"),
            t!("coord-height"),
        ];
        let mut all = vec![line(["X", "Y", "Z"], self.file)];
        all.extend(self.map.map(|p| line(map, p)));
        all
    }

    pub fn data(&self) -> Value {
        let round = |p: DVec3| p.to_array().map(|v| (v * 1e6).round() / 1e6);
        let mut out = json!({ "xyz": round(self.file) });
        if let Some(p) = self.map {
            out["easting_northing_height"] = json!(round(p));
        }
        out
    }
}

/// In meters, to paste in cells.
fn numbers(p: DVec3) -> String {
    p.to_array().map(|v| number(v, 4)).join("\t")
}

/// The points as a table, in meters, to paste in a spreadsheet.
pub fn table(places: &[Place]) -> String {
    let mut out = ["X", "Y", "Z"].map(|n| format!("{n} (m)")).join("\t");
    let map = places.iter().any(|p| p.map.is_some());
    if map {
        for name in [
            t!("coord-eastings"),
            t!("coord-northings"),
            t!("coord-height"),
        ] {
            out += &format!("\t{name} (m)");
        }
    }
    for p in places {
        out += "\n";
        out += &numbers(p.file);
        if map {
            out += "\t";
            out += &p.map.map_or("\t\t".into(), numbers);
        }
    }
    out
}

/// How far the center of the model is from the origin of the file.
pub fn distance_text(origin: DVec3) -> String {
    let at = display::point(origin.to_array(), 0, "; ");
    t!(
        "coord-distance-value",
        distance = display::measure(display::Kind::Length, origin.length(), "m", 0),
        at = at
    )
}

/// For whoever reads the data and not the window. `origin`: center of the
/// model, in the coordinates of the file.
pub fn data(model: &IfcModel, survey: &ModelSurvey, origin: DVec3) -> Value {
    let (mut out, mut from) = (Map::new(), Map::new());
    out.insert("georeferenced".into(), json!(survey.map.is_some()));
    for f in facts(model, survey) {
        let Some(said) = &f.said else {
            continue;
        };
        let value = match said {
            Said::Text(s) => json!(s),
            Said::Number(v) => json!((v * 1e9).round() / 1e9),
        };
        out.insert(f.key.into(), value);
        from.extend(f.source().map(|s| (f.key.to_owned(), json!(s))));
    }
    out.insert("from".into(), Value::Object(from));
    out.insert("model_center".into(), json!(origin.to_array()));
    out.insert(
        "distance_from_origin".into(),
        json!(origin.length().round()),
    );
    Value::Object(out)
}
