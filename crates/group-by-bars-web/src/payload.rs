//! Scene payload: the small JSON document that parameterises one group-by-bars plate.
//!
//! Each group is pre-aggregated: a key, a row `count`, and a `sum` of the measured column.
//! `measure` picks what a bar shows: the count, the sum, or the mean (`sum / count`).
//! `placeholder` marks a group whose figures are not yet measured; it is carried through
//! so the authoring step can refuse to publish it.

use serde::Deserialize;

/// What a bar's height measures.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Measure {
    Count,
    Sum,
    Mean,
}

/// Display order of the bars once they sort.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Order {
    /// Largest measure first.
    Desc,
    /// Smallest measure first.
    Asc,
    /// Alphabetical by key.
    Key,
}

/// One keyed group: the rows that fall into one bar.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Group {
    pub key: String,
    pub count: u64,
    #[serde(default)]
    pub sum: f64,
    #[serde(default)]
    pub placeholder: bool,
}

/// The whole scene payload.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Payload {
    pub measure: Measure,
    pub order: Order,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub highlight: Option<String>,
    pub groups: Vec<Group>,
}

impl Payload {
    /// Parse and validate a payload from its JSON text.
    pub fn parse(json: &str) -> Result<Self, String> {
        let payload: Self = serde_json::from_str(json).map_err(|e| e.to_string())?;
        payload.validate()?;
        Ok(payload)
    }

    fn validate(&self) -> Result<(), String> {
        if self.groups.is_empty() {
            return Err("groups must not be empty".into());
        }
        for (i, group) in self.groups.iter().enumerate() {
            if group.key.trim().is_empty() {
                return Err(format!("group {i} has an empty key"));
            }
            if self.groups[..i].iter().any(|g| g.key == group.key) {
                return Err(format!("duplicate group key '{}'", group.key));
            }
        }
        if let Some(h) = &self.highlight {
            if !self.groups.iter().any(|g| &g.key == h) {
                return Err(format!("highlight '{h}' is not a group key"));
            }
        }
        Ok(())
    }

    /// The bar value of one group under this payload's measure.
    #[must_use]
    pub fn value(&self, group: &Group) -> f64 {
        match self.measure {
            Measure::Count => group.count as f64,
            Measure::Sum => group.sum,
            Measure::Mean if group.count == 0 => 0.0,
            Measure::Mean => group.sum / group.count as f64,
        }
    }

    /// Number of decimal places used when a bar's value is printed.
    #[must_use]
    pub const fn decimals(&self) -> usize {
        match self.measure {
            Measure::Count => 0,
            Measure::Sum => 1,
            Measure::Mean => 2,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const VALID: &str = r#"{"measure":"mean","order":"desc","title":"Goals",
        "highlight":"B","groups":[
        {"key":"A","count":4,"sum":10.0},
        {"key":"B","count":2,"sum":7.0,"placeholder":true}]}"#;

    #[test]
    fn parses_a_valid_payload() {
        let p = Payload::parse(VALID).expect("valid payload");
        assert_eq!(p.measure, Measure::Mean);
        assert_eq!(p.order, Order::Desc);
        assert_eq!(p.title, "Goals");
        assert_eq!(p.highlight.as_deref(), Some("B"));
        assert_eq!(p.groups.len(), 2);
        assert!(!p.groups[0].placeholder);
        assert!(p.groups[1].placeholder);
    }

    #[test]
    fn optional_fields_default() {
        let p =
            Payload::parse(r#"{"measure":"count","order":"key","groups":[{"key":"A","count":3}]}"#)
                .expect("minimal payload");
        assert_eq!(p.title, "");
        assert_eq!(p.highlight, None);
        assert_eq!(p.groups[0].sum, 0.0);
    }

    #[test]
    fn rejects_malformed_json_and_unknown_fields() {
        assert!(Payload::parse("{not json").is_err());
        let extra =
            r#"{"measure":"count","order":"key","bogus":1,"groups":[{"key":"A","count":1}]}"#;
        assert!(Payload::parse(extra).is_err());
        let extra_group =
            r#"{"measure":"count","order":"key","groups":[{"key":"A","count":1,"x":2}]}"#;
        assert!(Payload::parse(extra_group).is_err());
    }

    #[test]
    fn rejects_empty_groups() {
        let err = Payload::parse(r#"{"measure":"count","order":"key","groups":[]}"#).unwrap_err();
        assert!(err.contains("must not be empty"));
    }

    #[test]
    fn rejects_blank_key() {
        let err = Payload::parse(
            r#"{"measure":"count","order":"key","groups":[{"key":"  ","count":1}]}"#,
        )
        .unwrap_err();
        assert!(err.contains("empty key"));
    }

    #[test]
    fn rejects_duplicate_key() {
        let err = Payload::parse(
            r#"{"measure":"count","order":"key","groups":[{"key":"A","count":1},{"key":"A","count":2}]}"#,
        )
        .unwrap_err();
        assert!(err.contains("duplicate group key 'A'"));
    }

    #[test]
    fn rejects_unknown_highlight() {
        let err = Payload::parse(
            r#"{"measure":"count","order":"key","highlight":"Z","groups":[{"key":"A","count":1}]}"#,
        )
        .unwrap_err();
        assert!(err.contains("highlight 'Z'"));
    }

    #[test]
    fn value_follows_the_measure() {
        let p = Payload::parse(VALID).expect("valid payload");
        assert!((p.value(&p.groups[0]) - 2.5).abs() < 1e-12);
        assert!((p.value(&p.groups[1]) - 3.5).abs() < 1e-12);
        let mut count = p.clone();
        count.measure = Measure::Count;
        assert!((count.value(&count.groups[0]) - 4.0).abs() < 1e-12);
        let mut sum = p.clone();
        sum.measure = Measure::Sum;
        assert!((sum.value(&sum.groups[0]) - 10.0).abs() < 1e-12);
        let empty = Group {
            key: "E".into(),
            count: 0,
            sum: 5.0,
            placeholder: false,
        };
        assert_eq!(p.value(&empty), 0.0);
    }

    #[test]
    fn decimals_follow_the_measure() {
        let mut p = Payload::parse(VALID).expect("valid payload");
        assert_eq!(p.decimals(), 2);
        p.measure = Measure::Sum;
        assert_eq!(p.decimals(), 1);
        p.measure = Measure::Count;
        assert_eq!(p.decimals(), 0);
    }
}
