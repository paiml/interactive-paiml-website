//! `api/v1/build.json`: the commit the built site was made from, and that commit's committer time.
//!
//! The payload is exactly `{"commit": "<SITE_COMMIT>", "commit_time": "<SITE_COMMIT_TIME>"}`.
//! The values come from `BuildStamp`, which validates them (40 lowercase hex, strict ISO 8601)
//! before they reach this module. An unset stamp renders `"unknown"` for both keys, never a guess.

use serde::Serialize;

use crate::stamp::BuildStamp;

/// Value written for both keys when no build stamp is set.
pub const UNKNOWN: &str = "unknown";

#[derive(Serialize)]
struct BuildJson<'a> {
    commit: &'a str,
    commit_time: &'a str,
}

/// Render `api/v1/build.json` for `stamp`, or `"unknown"` for both keys when it is unset.
pub fn render(stamp: Option<&BuildStamp>) -> String {
    let (commit, commit_time) = match stamp {
        Some(s) => (s.commit(), s.time()),
        None => (UNKNOWN, UNKNOWN),
    };
    let mut json = serde_json::to_string_pretty(&BuildJson {
        commit,
        commit_time,
    })
    .expect("build.json serializes");
    json.push('\n');
    json
}

#[cfg(test)]
mod tests {
    use super::*;

    const COMMIT: &str = "0123456789abcdef0123456789abcdef01234567";
    const TIME: &str = "2026-12-08T19:03:22Z";

    #[test]
    fn valid_stamp_writes_exactly_the_two_keys() {
        let stamp = BuildStamp::new(COMMIT, TIME).expect("valid stamp");
        let text = render(Some(&stamp));
        let v: serde_json::Value = serde_json::from_str(&text).expect("valid JSON");
        let obj = v.as_object().expect("object");
        assert_eq!(obj.len(), 2);
        assert_eq!(v["commit"], COMMIT);
        assert_eq!(v["commit_time"], TIME);
        assert!(text.ends_with("}\n"));
        assert_eq!(render(Some(&stamp)), text, "same stamp, same bytes");
    }

    #[test]
    fn unset_stamp_writes_unknown_for_both_keys() {
        let v: serde_json::Value = serde_json::from_str(&render(None)).expect("valid JSON");
        assert_eq!(v["commit"], UNKNOWN);
        assert_eq!(v["commit_time"], UNKNOWN);
    }

    #[test]
    fn malformed_values_never_reach_render() {
        assert!(BuildStamp::from_values(Some("abc".into()), Some(TIME.into())).is_err());
        assert!(BuildStamp::from_values(Some(COMMIT.into()), Some("yesterday".into())).is_err());
    }
}
