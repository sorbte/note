//! Minimal line-based diff used by the conflict view to show the disk version
//! and the local unsaved version side by side. Pure and deterministic; no
//! external crates.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DiffOp {
    Equal,
    Delete,
    Insert,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiffLine {
    pub op: DiffOp,
    pub text: String,
}

/// Longest-common-subsequence line diff: `Delete` lines belong to `old`,
/// `Insert` lines belong to `new`, `Equal` lines are common.
pub fn line_diff(old: &str, new: &str) -> Vec<DiffLine> {
    let a: Vec<&str> = old.lines().collect();
    let b: Vec<&str> = new.lines().collect();
    // Guard against pathological memory use on very large notes.
    if a.len().saturating_mul(b.len()) > 4_000_000 {
        let mut out: Vec<DiffLine> = a
            .iter()
            .map(|line| DiffLine {
                op: DiffOp::Delete,
                text: (*line).to_string(),
            })
            .collect();
        out.extend(b.iter().map(|line| DiffLine {
            op: DiffOp::Insert,
            text: (*line).to_string(),
        }));
        return out;
    }
    let n = a.len();
    let m = b.len();
    // dp[i][j] = LCS length of a[i..] and b[j..]
    let mut dp = vec![vec![0u32; m + 1]; n + 1];
    for i in (0..n).rev() {
        for j in (0..m).rev() {
            dp[i][j] = if a[i] == b[j] {
                dp[i + 1][j + 1] + 1
            } else {
                dp[i + 1][j].max(dp[i][j + 1])
            };
        }
    }
    let mut out = Vec::with_capacity(n + m);
    let (mut i, mut j) = (0usize, 0usize);
    while i < n && j < m {
        if a[i] == b[j] {
            out.push(DiffLine {
                op: DiffOp::Equal,
                text: a[i].to_string(),
            });
            i += 1;
            j += 1;
        } else if dp[i + 1][j] >= dp[i][j + 1] {
            out.push(DiffLine {
                op: DiffOp::Delete,
                text: a[i].to_string(),
            });
            i += 1;
        } else {
            out.push(DiffLine {
                op: DiffOp::Insert,
                text: b[j].to_string(),
            });
            j += 1;
        }
    }
    while i < n {
        out.push(DiffLine {
            op: DiffOp::Delete,
            text: a[i].to_string(),
        });
        i += 1;
    }
    while j < m {
        out.push(DiffLine {
            op: DiffOp::Insert,
            text: b[j].to_string(),
        });
        j += 1;
    }
    out
}

/// Counts of deleted (old-only) and inserted (new-only) lines.
pub fn diff_stats(diff: &[DiffLine]) -> (usize, usize) {
    let mut deleted = 0;
    let mut inserted = 0;
    for line in diff {
        match line.op {
            DiffOp::Delete => deleted += 1,
            DiffOp::Insert => inserted += 1,
            DiffOp::Equal => {}
        }
    }
    (deleted, inserted)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn diff_reports_changed_lines() {
        let diff = line_diff("a\nb\nc\n", "a\nx\nc\n");
        let ops: Vec<(DiffOp, &str)> = diff.iter().map(|l| (l.op, l.text.as_str())).collect();
        assert!(ops.contains(&(DiffOp::Equal, "a")));
        assert!(ops.contains(&(DiffOp::Delete, "b")));
        assert!(ops.contains(&(DiffOp::Insert, "x")));
        assert!(ops.contains(&(DiffOp::Equal, "c")));
        assert_eq!(diff_stats(&diff), (1, 1));
    }

    #[test]
    fn identical_texts_have_no_changes() {
        let diff = line_diff("one\ntwo", "one\ntwo");
        assert!(diff.iter().all(|l| l.op == DiffOp::Equal));
        assert_eq!(diff_stats(&diff), (0, 0));
        let empty_add = line_diff("", "new line");
        assert_eq!(
            empty_add,
            vec![DiffLine {
                op: DiffOp::Insert,
                text: "new line".into()
            }]
        );
    }
}
