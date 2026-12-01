//! Helpers that many test files share.

/// One line of `part` holds each name of a group, for each group.
pub fn lines_hold(part: &str, groups: &[&[&str]]) {
    for names in groups {
        let all = |l: &str| names.iter().all(|n| l.contains(n));
        assert!(part.lines().any(all), "no line with {names:?}");
    }
}
