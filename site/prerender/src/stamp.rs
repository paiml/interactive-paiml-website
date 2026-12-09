//! Build provenance stamp: the real commit and committer time a build was made at.
//!
//! The stamp is an INPUT to the prerenderer (no wall clock, no derived pseudo-commit), so the
//! offline build stays byte-identical for a given commit. `BuildStamp::from_env` reads
//! `SITE_COMMIT` and `SITE_COMMIT_TIME` (the Makefile exports them from `git rev-parse HEAD` and
//! `git show -s --format=%cI HEAD`); the gate asks git itself (`BuildStamp::from_git`).

use std::path::Path;
use std::process::Command;

/// Environment variable carrying the 40-hex commit the site is built from.
pub const ENV_COMMIT: &str = "SITE_COMMIT";

/// Environment variable carrying that commit's committer time (strict ISO 8601, `git %cI`).
pub const ENV_COMMIT_TIME: &str = "SITE_COMMIT_TIME";

/// Commit hash and committer time that a build is stamped with.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BuildStamp {
    commit: String,
    time: String,
}

fn is_lower_hex_40(s: &str) -> bool {
    s.len() == 40 && s.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

fn is_commit_time(s: &str) -> bool {
    let shape: String = s
        .chars()
        .map(|c| if c.is_ascii_digit() { 'd' } else { c })
        .collect();
    matches!(
        shape.as_str(),
        "dddd-dd-ddTdd:dd:ddZ" | "dddd-dd-ddTdd:dd:dd+dd:dd" | "dddd-dd-ddTdd:dd:dd-dd:dd"
    )
}

impl BuildStamp {
    /// Validate and wrap a commit (40 lowercase hex) and a committer time (strict ISO 8601).
    pub fn new(commit: &str, time: &str) -> Result<Self, String> {
        if !is_lower_hex_40(commit) {
            return Err(format!(
                "build stamp: commit '{commit}' is not a 40-hex commit hash"
            ));
        }
        if !is_commit_time(time) {
            return Err(format!(
                "build stamp: commit time '{time}' is not strict ISO 8601 (YYYY-MM-DDTHH:MM:SS with Z or +HH:MM)"
            ));
        }
        Ok(Self {
            commit: commit.to_string(),
            time: time.to_string(),
        })
    }

    /// Build a stamp from optional raw values; an absent value is an error, never a default.
    pub fn from_values(commit: Option<String>, time: Option<String>) -> Result<Self, String> {
        let commit = commit.ok_or(format!("build stamp: {ENV_COMMIT} is not set"))?;
        let time = time.ok_or(format!("build stamp: {ENV_COMMIT_TIME} is not set"))?;
        Self::new(commit.trim(), time.trim())
    }

    /// Read the stamp from `SITE_COMMIT` and `SITE_COMMIT_TIME`.
    pub fn from_env() -> Result<Self, String> {
        Self::from_values(
            std::env::var(ENV_COMMIT).ok(),
            std::env::var(ENV_COMMIT_TIME).ok(),
        )
    }

    /// Ask git for the HEAD commit and committer time of the repository containing `dir`.
    pub fn from_git(dir: &Path) -> Result<Self, String> {
        Self::from_git_program("git", dir)
    }

    /// `from_git` with an explicit git executable (so a missing executable is testable).
    pub fn from_git_program(program: &str, dir: &Path) -> Result<Self, String> {
        let commit = git_stdout(program, dir, &["rev-parse", "HEAD"])?;
        let time = git_stdout(program, dir, &["show", "-s", "--format=%cI", "HEAD"])?;
        Self::new(&commit, &time)
    }

    /// The 40-hex commit.
    pub fn commit(&self) -> &str {
        &self.commit
    }

    /// The committer time, strict ISO 8601.
    pub fn time(&self) -> &str {
        &self.time
    }
}

fn git_stdout(program: &str, dir: &Path, args: &[&str]) -> Result<String, String> {
    let out = Command::new(program)
        .arg("-C")
        .arg(dir)
        .args(args)
        .output()
        .map_err(|e| format!("build stamp: cannot run {program}: {e}"))?;
    if !out.status.success() {
        return Err(format!(
            "build stamp: {program} {} failed in {}: {}",
            args.join(" "),
            dir.display(),
            String::from_utf8_lossy(&out.stderr).trim()
        ));
    }
    Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    const COMMIT: &str = "0123456789abcdef0123456789abcdef01234567";

    #[test]
    fn accepts_real_shapes_and_refuses_malformed_values() {
        for time in [
            "2026-12-08T14:03:22-05:00",
            "2026-12-08T19:03:22+00:00",
            "2026-12-08T19:03:22Z",
        ] {
            let s = BuildStamp::new(COMMIT, time).expect("valid stamp");
            assert_eq!(s.commit(), COMMIT);
            assert_eq!(s.time(), time);
        }
        for bad_commit in [
            "",
            "abc",
            &COMMIT.to_uppercase(),
            &COMMIT.replace('0', "g"),
            &format!("{COMMIT}0"),
        ] {
            let err = BuildStamp::new(bad_commit, "2026-12-08T19:03:22Z").unwrap_err();
            assert!(err.contains("40-hex"), "{err}");
        }
        for bad_time in [
            "",
            "2026-12-08",
            "2026-12-08 19:03:22Z",
            "2026-12-08T19:03:22",
            "2026-12-08T19:03:22+0000",
            "yesterday",
        ] {
            let err = BuildStamp::new(COMMIT, bad_time).unwrap_err();
            assert!(err.contains("ISO 8601"), "{err}");
        }
    }

    #[test]
    fn absent_values_are_refused_not_defaulted() {
        let time = Some("2026-12-08T19:03:22Z".to_string());
        let commit = Some(COMMIT.to_string());
        assert!(BuildStamp::from_values(None, time.clone())
            .unwrap_err()
            .contains(ENV_COMMIT));
        assert!(BuildStamp::from_values(commit.clone(), None)
            .unwrap_err()
            .contains(ENV_COMMIT_TIME));
        let ok = BuildStamp::from_values(Some(format!("{COMMIT}\n")), time).expect("trimmed");
        assert_eq!(ok.commit(), COMMIT);
        assert!(BuildStamp::from_values(commit, Some("never".into())).is_err());
    }

    #[test]
    fn git_stamp_matches_this_checkout_and_refuses_non_repos() {
        let here = Path::new(env!("CARGO_MANIFEST_DIR"));
        let stamp = BuildStamp::from_git(here).expect("tests run inside a git checkout");
        let head = Command::new("git")
            .arg("-C")
            .arg(here)
            .args(["rev-parse", "HEAD"])
            .output()
            .unwrap();
        assert_eq!(
            stamp.commit(),
            String::from_utf8_lossy(&head.stdout).trim(),
            "stamp commit is git HEAD"
        );

        let not_a_repo = std::env::temp_dir().join(format!("ipaiml-stamp-{}", std::process::id()));
        std::fs::create_dir_all(&not_a_repo).unwrap();
        let err = BuildStamp::from_git(&not_a_repo).unwrap_err();
        assert!(err.contains("failed in"), "{err}");
        let _ = std::fs::remove_dir_all(&not_a_repo);

        let err = BuildStamp::from_git_program("/nonexistent/git-binary", here).unwrap_err();
        assert!(err.contains("cannot run"), "{err}");
    }
}
