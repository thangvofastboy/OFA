//! Branch patterns of protected branches: `*` matches any run of characters
//! but `/`, `**` any run at all, and `?` one character other than `/`.
//! `**/` also matches no directory, so `release/**/x` matches `release/x`.
//! Everything else matches itself, case and all.

/// Whether `branch` matches `glob` as a whole.
pub(crate) fn glob_matches(glob: &str, branch: &str) -> bool {
    let glob: Vec<char> = glob.trim().chars().collect();
    let text: Vec<char> = branch.chars().collect();
    let (g, t) = (glob.len(), text.len());
    // `rows[i][j]`: whether `glob[i..]` matches `text[j..]`. Filled from the
    // ends, so the time is the product of the lengths whatever the pattern,
    // with no backtracking.
    let mut rows = vec![vec![false; t + 1]; g + 1];
    rows[g][t] = true;
    for i in (0..g).rev() {
        let double = glob[i] == '*' && glob.get(i + 1) == Some(&'*');
        let mut any_after = false;
        for j in (0..=t).rev() {
            rows[i][j] = if double {
                let rest = i + 2;
                // Some split from `j` on matches the rest of the pattern.
                any_after = any_after || rows[rest][j];
                any_after || (glob.get(rest) == Some(&'/') && rows[rest + 1][j])
            } else {
                match glob[i] {
                    '*' => rows[i + 1][j] || (j < t && text[j] != '/' && rows[i][j + 1]),
                    '?' => j < t && text[j] != '/' && rows[i + 1][j + 1],
                    literal => j < t && text[j] == literal && rows[i + 1][j + 1],
                }
            };
        }
    }
    rows[0][0]
}
