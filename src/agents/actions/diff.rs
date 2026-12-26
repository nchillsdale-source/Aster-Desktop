//! Produce a complete, plain unified diff. A single hunk with the longest
//! shared prefix/suffix removed is linear in file size, even for a model
//! reply consisting entirely of thousands of tiny repeated lines.
use std::fmt::Write;

pub(super) fn changes(path: &str, old: Option<&str>, new: Option<&str>) -> String {
    let left = old.unwrap_or("").split_inclusive('\n').collect::<Vec<_>>();
    let right = new.unwrap_or("").split_inclusive('\n').collect::<Vec<_>>();
    let prefix = left.iter().zip(&right).take_while(|(a, b)| a == b).count();
    let suffix = left[prefix..]
        .iter()
        .rev()
        .zip(right[prefix..].iter().rev())
        .take_while(|(a, b)| a == b)
        .count();
    let start = prefix.saturating_sub(2);
    let end = suffix.min(2);
    let cut_l = left.len() - suffix;
    let cut_r = right.len() - suffix;
    let from = old.map_or_else(|| "/dev/null".to_owned(), |_| format!("a/{path}"));
    let to = new.map_or_else(|| "/dev/null".to_owned(), |_| format!("b/{path}"));
    let range = |cut: usize| {
        let count = cut + end - start;
        format!("{},{}", start + usize::from(count != 0), count)
    };
    let mut out = format!(
        "--- {from}\n+++ {to}\n@@ -{} +{} @@\n",
        range(cut_l),
        range(cut_r)
    );
    for (mark, lines) in [
        (' ', &left[start..prefix]),
        ('-', &left[prefix..cut_l]),
        ('+', &right[prefix..cut_r]),
        (' ', &right[cut_r..cut_r + end]),
    ] {
        for line in lines {
            out.push(mark);
            out.push_str(line);
            if !line.ends_with('\n') {
                writeln!(&mut out, "\n\\ No newline at end of file").unwrap();
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn additions_removals_and_final_newlines_are_distinct() {
        assert_eq!(
            changes("a.txt", None, Some("one\n")),
            "--- /dev/null\n+++ b/a.txt\n@@ -0,0 +1,1 @@\n+one\n"
        );
        assert_eq!(
            changes("a.txt", Some("one\n"), None),
            "--- a/a.txt\n+++ /dev/null\n@@ -1,1 +0,0 @@\n-one\n"
        );
        let diff = changes("a.txt", Some("A\nB\nC"), Some("A\nD\nC\n"));
        assert!(diff.contains(" A\n-B\n-C\n\\ No newline at end of file\n+D\n+C\n"));
        let diff = changes("a.txt", Some("A\nB\nC\nD\nE\nF\n"), Some("A\nB\nC\nE\nF\n"));
        assert!(diff.contains("@@ -2,5 +2,4 @@\n B\n C\n-D\n E\n F\n"));
    }
}
