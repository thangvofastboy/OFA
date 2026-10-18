//! Protected branch globs as POSIX `case` patterns, for the hook's own
//! check when the `ofa` executable is out of reach.
//!
//! [`crate::policy::glob_matches`] reads `*` and `?` as never matching `/`,
//! `**` as matching anything, and `**/` as also matching no directory. A
//! shell pattern's `*` and `?` match `/` too, so each pattern carries the
//! number of `/` a branch must hold: with it, a glob of single wildcards
//! matches exactly as the policy does, since every `/` of the branch must
//! then be one of the pattern's own. A glob mixing `**` with single
//! wildcards cannot carry a count; its pattern matches every branch the
//! glob does and possibly more, so the fallback refuses more, never less.
//! A glob holding a character Git forbids in branch names (such as `[` or
//! `\`) matches no branch at all and gives no pattern.

/// The most `**/` alternatives one glob expands to; a glob with more
/// becomes `*`, which refuses every push to a branch.
const MAX_ALTERNATIVES: usize = 8;

/// One `case` pattern, with the number of `/` a matching branch holds, or
/// `None` when any number will do.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Pattern {
    pub(crate) slashes: Option<usize>,
    pub(crate) pattern: String,
}

impl Pattern {
    /// The line the hook's `protected` file holds: `pattern COUNT PATTERN`,
    /// with `-` for any count.
    pub(crate) fn line(&self) -> String {
        let count = self
            .slashes
            .map_or_else(|| "-".to_owned(), |count| count.to_string());
        format!("pattern {count} {}", self.pattern)
    }
}

/// Whether Git refuses `c` in a branch name, so a glob holding it matches
/// no real branch.
fn forbidden(c: char) -> bool {
    c.is_control() || c.is_whitespace() || matches!(c, '[' | '\\' | '~' | '^' | ':')
}

/// The patterns of `glob`; none when it can match no branch.
pub(crate) fn patterns(glob: &str) -> Vec<Pattern> {
    let glob = glob.trim();
    if glob.is_empty() || glob.chars().any(forbidden) {
        return Vec::new();
    }
    expand(glob)
        .into_iter()
        .map(|alternative| {
            // Without `**`, every wildcard stops at `/`: the count makes
            // the match exact. With it there is no count to keep; the
            // shell's `*` is then exactly `**`, and a single wildcard
            // beside it may match more than the glob does.
            let slashes = (!alternative.contains("**")).then(|| alternative.matches('/').count());
            Pattern {
                slashes,
                pattern: collapse(&alternative),
            }
        })
        .collect()
}

/// Whether the patterns of `glob` match exactly the branches it does,
/// rather than more.
#[cfg(test)]
pub(crate) fn exact(glob: &str) -> bool {
    let choices = glob.trim().matches("**/").count();
    if 1_usize
        .checked_shl(choices as u32)
        .is_none_or(|n| n > MAX_ALTERNATIVES)
    {
        return false;
    }
    expand(glob.trim())
        .iter()
        .all(|alternative| !alternative.contains("**") || !has_single(alternative))
}

/// `glob` with each `**/` either kept as `**/` or dropped, every choice;
/// `*` alone past [`MAX_ALTERNATIVES`].
fn expand(glob: &str) -> Vec<String> {
    let parts: Vec<&str> = glob.split("**/").collect();
    let choices = parts.len() - 1;
    if choices == 0 {
        return vec![glob.to_owned()];
    }
    if 1_usize
        .checked_shl(choices as u32)
        .is_none_or(|n| n > MAX_ALTERNATIVES)
    {
        return vec!["**".to_owned()];
    }
    (0..1_usize << choices)
        .map(|mask| {
            let mut text = parts[0].to_owned();
            for (index, part) in parts[1..].iter().enumerate() {
                if mask & (1 << index) != 0 {
                    text.push_str("**/");
                }
                text.push_str(part);
            }
            text
        })
        .collect()
}

/// Runs of `*` as one: the shell's `*` already matches anything.
fn collapse(glob: &str) -> String {
    let mut out = String::with_capacity(glob.len());
    for c in glob.chars() {
        if c == '*' && out.ends_with('*') {
            continue;
        }
        out.push(c);
    }
    out
}

/// Whether `glob` holds a `?` or a `*` that is not part of `**`.
#[cfg(test)]
fn has_single(glob: &str) -> bool {
    let chars: Vec<char> = glob.chars().collect();
    chars.iter().enumerate().any(|(index, c)| match c {
        '?' => true,
        '*' => chars.get(index + 1) != Some(&'*') && (index == 0 || chars[index - 1] != '*'),
        _ => false,
    })
}

/// The `protected` file the hook reads: the run member's push scope, then
/// one line per pattern of `globs`.
pub(crate) fn file(scope: crate::company::PushScope, globs: &[String]) -> String {
    let mut text = String::from(
        "# ofa-managed: protected branch patterns for the pre-push hook; OFA rewrites this file\n",
    );
    text.push_str(&format!("scope {}\n", scope.key()));
    for glob in globs {
        for pattern in patterns(glob) {
            text.push_str(&pattern.line());
            text.push('\n');
        }
    }
    text
}
