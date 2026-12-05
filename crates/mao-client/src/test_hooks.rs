//! The environment variables that make the client play by itself, for unattended live tests: `MAO_AUTOPLAY` (target,
//! follow, attack, loot ... on a clock, `net.rs`) and `MAO_CAMERA_SCRIPT` (keys, clicks, casts and chat lines on a
//! clock, `viewer.rs`). They are read only in a build with the `test-hooks` feature, which a build for working on the
//! client has and the released packages do not (`tools/package*.{ps1,sh}` build with `--no-default-features`): a
//! released client is not a ready-made bot. See docs/research/MULTIBOXING.md, option H.

/// A test hook's variable: its value in a build with `test-hooks`, never in one without.
pub fn var(name: &str) -> Option<String> {
    kept(std::env::var(name).ok())
}

/// A hook's value as the build keeps it: as set with `test-hooks`, none without.
fn kept(value: Option<String>) -> Option<String> {
    value.filter(|_| cfg!(feature = "test-hooks"))
}

#[cfg(test)]
mod tests {
    /// Without the feature a hook's value is dropped, whatever it is set to.
    #[test]
    fn the_hooks_follow_the_feature() {
        assert_eq!(super::kept(Some("5:attack".into())).is_some(), cfg!(feature = "test-hooks"));
        assert_eq!(super::kept(None), None);
    }
}
