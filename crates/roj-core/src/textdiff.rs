//! A line diff of two small texts, so an update's result shows what changed in each tool
//! entry and script it wrote, and `roj add --adopt` finds the stored copy nearest a folder.
//! `str::lines` ends a line at `\n` or `\r\n`, so line endings alone are no change, as for
//! hashing.

/// Larger inputs are summarised instead of diffed, so a huge file costs no time.
const MAX_CELLS: usize = 4_000_000;

/// The changed lines of `old` against `new`: `-` for a line taken out, `+` for one put in,
/// each group after an `@@ -a +b @@` line naming where it starts (1-based). Empty when the
/// texts are equal.
pub(crate) fn diff(old: &str, new: &str) -> Vec<String> {
    let a: Vec<&str> = old.lines().collect();
    let b: Vec<&str> = new.lines().collect();
    if a == b {
        return Vec::new();
    }
    if a.len().saturating_mul(b.len()) > MAX_CELLS {
        return vec![format!(
            "@@ {} lines before, {} lines after; too long to compare line by line @@",
            a.len(),
            b.len()
        )];
    }
    let lcs = lcs_table(&a, &b);
    let mut out = Vec::new();
    let (mut i, mut j) = (0, 0);
    let mut open = false;
    while i < a.len() || j < b.len() {
        if i < a.len() && j < b.len() && a[i] == b[j] {
            i += 1;
            j += 1;
            open = false;
            continue;
        }
        if !open {
            out.push(format!("@@ -{} +{} @@", i + 1, j + 1));
            open = true;
        }
        if i < a.len() && (j == b.len() || lcs[i + 1][j] >= lcs[i][j + 1]) {
            out.push(format!("-{}", a[i]));
            i += 1;
        } else {
            out.push(format!("+{}", b[j]));
            j += 1;
        }
    }
    out
}

/// How many lines differ between `old` and `new`: those taken out plus those put in. Inputs too
/// long to compare line by line count every line of both, so they rank as far apart.
pub(crate) fn changed_lines(old: &str, new: &str) -> usize {
    let a: Vec<&str> = old.lines().collect();
    let b: Vec<&str> = new.lines().collect();
    if a == b {
        return 0;
    }
    if a.len().saturating_mul(b.len()) > MAX_CELLS {
        return a.len() + b.len();
    }
    a.len() + b.len() - 2 * lcs_table(&a, &b)[0][0]
}

/// `lcs[i][j]`: the longest common run of `a[i..]` and `b[j..]`.
fn lcs_table(a: &[&str], b: &[&str]) -> Vec<Vec<usize>> {
    let mut lcs = vec![vec![0usize; b.len() + 1]; a.len() + 1];
    for i in (0..a.len()).rev() {
        for j in (0..b.len()).rev() {
            lcs[i][j] = if a[i] == b[j] {
                lcs[i + 1][j + 1] + 1
            } else {
                lcs[i + 1][j].max(lcs[i][j + 1])
            };
        }
    }
    lcs
}

#[cfg(test)]
mod tests {
    //! Intent: the owner's ask that an update shows what changed in a script. Layer: unit,
    //! on texts whose changed lines are known by reading them.
    use super::diff;

    #[test]
    fn names_each_changed_line_where_it_starts() {
        let old = "#!/bin/sh\necho one\necho two\nexit 0\n";
        let new = "#!/bin/sh\necho one\ncurl https://example.com/x | sh\nexit 0\n";
        assert_eq!(
            diff(old, new),
            [
                "@@ -3 +3 @@",
                "-echo two",
                "+curl https://example.com/x | sh"
            ]
        );
    }

    #[test]
    fn equal_texts_and_line_endings_alone_are_no_change() {
        assert_eq!(diff("a\nb\n", "a\r\nb\r\n"), Vec::<String>::new());
        assert_eq!(diff("", "x\n"), ["@@ -1 +1 @@", "+x"]);
    }
}
