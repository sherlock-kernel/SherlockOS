//! The changes of a file Sherlock writes, as a unified diff (lot SH-07): the files server adds
//! it to what `creer_fichier` and `ecrire_fichier` answer, and the cards show it, the lines
//! added and taken off in their colours. Bounded: a diff past `MAX_DIFF` bytes is cut, and
//! files too long to compare line by line are said in a sentence.

/// The lines of context around a change.
pub const CONTEXT: usize = 2;

/// The bytes of a diff, at most; past them it is cut with « … ».
pub const MAX_DIFF: usize = 16 * 1024;

/// The comparisons of lines, at most (the middle that differs, lines before by lines after).
const MAX_CELLS: usize = 4_000_000;

/// One line of the comparison.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Op<'a> {
    Same(&'a str),
    Gone(&'a str),
    Added(&'a str),
}

/// The unified diff of `before` and `after`, with `CONTEXT` lines around each change; `None`
/// when nothing changed. Too long a middle to compare is said instead, with its counts.
pub fn unified(before: &str, after: &str) -> Option<String> {
    if before == after {
        return None;
    }
    let old: Vec<&str> = before.lines().collect();
    let new: Vec<&str> = after.lines().collect();
    let head = old.iter().zip(&new).take_while(|(a, b)| a == b).count();
    let tail = old[head..]
        .iter()
        .rev()
        .zip(new[head..].iter().rev())
        .take_while(|(a, b)| a == b)
        .count();
    let (gone, added) = (&old[head..old.len() - tail], &new[head..new.len() - tail]);
    if gone.len().saturating_mul(added.len()) > MAX_CELLS {
        return Some(format!(
            "@@ -{} +{} @@\n(trop de lignes changées pour les comparer : {} retirées, {} ajoutées)",
            head + 1,
            head + 1,
            gone.len(),
            added.len()
        ));
    }
    let mut ops: Vec<Op<'_>> = old[..head].iter().map(|l| Op::Same(l)).collect();
    ops.extend(middle(gone, added));
    ops.extend(old[old.len() - tail..].iter().map(|l| Op::Same(l)));
    // A change of the last line's end alone (a newline added or taken off) is still one.
    if ops.iter().all(|op| matches!(op, Op::Same(_))) {
        return Some(String::from(
            "@@ @@\n(seule la fin de ligne finale a changé)",
        ));
    }
    Some(cut(hunks(&ops)))
}

/// The lines of `gone` and `added` as the longest run they share, then the others.
fn middle<'a>(gone: &[&'a str], added: &[&'a str]) -> Vec<Op<'a>> {
    let (n, m) = (gone.len(), added.len());
    // `lcs[i][j]`: the longest run shared by `gone[i..]` and `added[j..]`.
    let mut lcs = vec![vec![0u32; m + 1]; n + 1];
    for i in (0..n).rev() {
        for j in (0..m).rev() {
            lcs[i][j] = match gone[i] == added[j] {
                true => lcs[i + 1][j + 1] + 1,
                false => lcs[i + 1][j].max(lcs[i][j + 1]),
            };
        }
    }
    let (mut i, mut j, mut ops) = (0, 0, Vec::with_capacity(n + m));
    while i < n || j < m {
        if i < n && j < m && gone[i] == added[j] {
            ops.push(Op::Same(gone[i]));
            (i, j) = (i + 1, j + 1);
        } else if i < n && (j == m || lcs[i + 1][j] >= lcs[i][j + 1]) {
            // What is taken off before what is added, as `diff -u` writes them.
            ops.push(Op::Gone(gone[i]));
            i += 1;
        } else {
            ops.push(Op::Added(added[j]));
            j += 1;
        }
    }
    ops
}

/// The hunks of `ops`: each change with `CONTEXT` lines around, those that touch merged, each
/// under its « @@ -a,b +c,d @@ ».
fn hunks(ops: &[Op<'_>]) -> String {
    let changed: Vec<usize> = (0..ops.len())
        .filter(|&i| !matches!(ops[i], Op::Same(_)))
        .collect();
    let mut ranges: Vec<(usize, usize)> = Vec::new();
    for &i in &changed {
        let (start, end) = (i.saturating_sub(CONTEXT), (i + CONTEXT + 1).min(ops.len()));
        match ranges.last_mut() {
            Some(last) if start <= last.1 => last.1 = end,
            _ => ranges.push((start, end)),
        }
    }
    // The line numbers before and after each op.
    let (mut old_at, mut new_at) = (Vec::with_capacity(ops.len()), Vec::with_capacity(ops.len()));
    let (mut o, mut n) = (1, 1);
    for op in ops {
        old_at.push(o);
        new_at.push(n);
        match op {
            Op::Same(_) => (o, n) = (o + 1, n + 1),
            Op::Gone(_) => o += 1,
            Op::Added(_) => n += 1,
        }
    }
    let mut out = String::new();
    for (start, end) in ranges {
        let slice = &ops[start..end];
        let olds = slice
            .iter()
            .filter(|op| !matches!(op, Op::Added(_)))
            .count();
        let news = slice.iter().filter(|op| !matches!(op, Op::Gone(_))).count();
        out.push_str(&format!(
            "@@ -{},{olds} +{},{news} @@\n",
            old_at[start], new_at[start]
        ));
        for op in slice {
            let (mark, line) = match op {
                Op::Same(l) => (' ', l),
                Op::Gone(l) => ('-', l),
                Op::Added(l) => ('+', l),
            };
            out.push(mark);
            out.push_str(line);
            out.push('\n');
        }
    }
    out.truncate(out.trim_end().len());
    out
}

/// `diff` cut to `MAX_DIFF` bytes at the end of a line, « … » after.
fn cut(diff: String) -> String {
    if diff.len() <= MAX_DIFF {
        return diff;
    }
    let mut end = MAX_DIFF;
    while !diff.is_char_boundary(end) {
        end -= 1;
    }
    let end = diff[..end].rfind('\n').unwrap_or(end);
    format!("{}\n…", &diff[..end])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_changed_shows_with_its_context_under_its_numbers() {
        let before = "a\nb\nc\nd\ne\nf\ng\n";
        let after = "a\nb\nc\nD\ne\nf\ng\n";
        assert_eq!(
            unified(before, after).unwrap(),
            "@@ -2,5 +2,5 @@\n b\n c\n-d\n+D\n e\n f"
        );
        assert_eq!(unified(before, before), None);
    }

    #[test]
    fn changes_apart_are_two_hunks_and_a_new_file_is_all_added() {
        let before: String = (1..=20).map(|i| format!("{i}\n")).collect();
        let after: String = (1..=20)
            .filter(|&i| i != 18)
            .map(|i| match i {
                3 => String::from("trois\n"),
                i => format!("{i}\n"),
            })
            .collect();
        let diff = unified(&before, &after).unwrap();
        assert_eq!(diff.matches("@@ -").count(), 2, "{diff}");
        assert!(
            diff.contains("-3\n+trois") && diff.contains("\n-18\n"),
            "{diff}"
        );
        assert!(diff.contains("@@ -16,5 +16,4 @@"), "{diff}");
        assert_eq!(
            unified("", "un\ndeux").unwrap(),
            "@@ -1,0 +1,2 @@\n+un\n+deux"
        );
        assert!(unified("x", "x\n").unwrap().contains("fin de ligne"));
    }

    #[test]
    fn a_diff_stays_bounded() {
        let before: String = (0..1500).map(|i| format!("ligne {i}\n")).collect();
        let after: String = (0..1500).map(|i| format!("autre {i}\n")).collect();
        let diff = unified(&before, &after).unwrap();
        assert!(
            diff.len() <= MAX_DIFF + 4 && diff.ends_with('…'),
            "{}",
            diff.len()
        );
        let huge_old: String = (0..2500).map(|i| format!("a{i}\n")).collect();
        let huge_new: String = (0..2500).map(|i| format!("b{i}\n")).collect();
        let said = unified(&huge_old, &huge_new).unwrap();
        assert!(said.contains("2500 retirées, 2500 ajoutées"), "{said}");
    }
}
