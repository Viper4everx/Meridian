//! Typo-tolerant matching for the drawer's search box.
//!
//! A score says how well a query matches a name: 0 means no match, higher
//! is better. In order of strength: the name starts with the query; a word
//! in the name starts with it; the name contains it; its letters appear in
//! order; or it is one or two typing mistakes away from the start of a word
//! (a letter missing, extra, swapped with its neighbour, or wrong).

/// Lowercase letters and digits only, so "PDF-Reader" and "pdf reader" match.
fn simplify(text: &str) -> String {
    text.chars()
        .filter(|c| c.is_alphanumeric() || c.is_whitespace())
        .flat_map(char::to_lowercase)
        .collect()
}

/// Typing mistakes between `a` and `b` (Damerau-Levenshtein, the "optimal
/// string alignment" kind): insertions, deletions, changes, and swaps of two
/// neighbouring letters each count as one.
pub fn mistakes(a: &str, b: &str) -> usize {
    let a: Vec<char> = a.chars().collect();
    let b: Vec<char> = b.chars().collect();
    let (n, m) = (a.len(), b.len());
    // d[i][j]: mistakes between the first i letters of a and first j of b.
    let mut d = vec![vec![0usize; m + 1]; n + 1];
    for (i, row) in d.iter_mut().enumerate() {
        row[0] = i;
    }
    for (j, cell) in d[0].iter_mut().enumerate() {
        *cell = j;
    }
    for i in 1..=n {
        for j in 1..=m {
            let change = usize::from(a[i - 1] != b[j - 1]);
            let mut best = (d[i - 1][j] + 1)
                .min(d[i][j - 1] + 1)
                .min(d[i - 1][j - 1] + change);
            if i > 1 && j > 1 && a[i - 1] == b[j - 2] && a[i - 2] == b[j - 1] {
                best = best.min(d[i - 2][j - 2] + 1);
            }
            d[i][j] = best;
        }
    }
    d[n][m]
}

/// Are the query's letters in the name, in order (gaps allowed)?
fn in_order(query: &str, name: &str) -> bool {
    let mut letters = name.chars();
    query
        .chars()
        .filter(|c| !c.is_whitespace())
        .all(|q| letters.any(|n| n == q))
}

/// How well `query` matches `name`: 0 = not at all.
pub fn score(query: &str, name: &str) -> u32 {
    let q = simplify(query);
    let q = q.trim();
    let n = simplify(name);
    if q.is_empty() {
        return 1;
    }
    let len_penalty = n.chars().count().min(99) as u32;
    if n.starts_with(q) {
        return 1000 - len_penalty;
    }
    if n.split_whitespace().any(|w| w.starts_with(q)) {
        return 800 - len_penalty;
    }
    if n.contains(q) {
        return 600 - len_penalty;
    }
    let q_len = q.chars().count();
    if q_len >= 2
        && in_order(q, &n)
        && q_len * 2 >= n.chars().filter(|c| !c.is_whitespace()).count()
    {
        return 400 - len_penalty;
    }
    // Typing mistakes: compare with each word's start of the same length
    // (and one letter longer or shorter). Short queries allow one mistake,
    // long ones two.
    let allowed = match q_len {
        0..=2 => 0,
        3..=6 => 1,
        _ => 2,
    };
    if allowed == 0 {
        return 0;
    }
    let best = n
        .split_whitespace()
        .chain(std::iter::once(n.as_str()))
        .flat_map(|word| {
            let letters: Vec<char> = word.chars().collect();
            let longest = letters.len();
            (q_len.saturating_sub(1)..=q_len + 1)
                .filter(move |len| *len <= longest && *len > 0)
                .map(move |len| letters[..len].iter().collect::<String>())
        })
        .map(|start| mistakes(q, &start))
        .min()
        .unwrap_or(usize::MAX);
    if best <= allowed {
        300 - 50 * best as u32 - len_penalty
    } else {
        0
    }
}

/// The best score over several names for one app (its Meridian name, its
/// program's own name, keywords).
pub fn best_score<'a>(query: &str, names: impl IntoIterator<Item = &'a str>) -> u32 {
    names
        .into_iter()
        .enumerate()
        // The first name (what people see) counts a little more.
        .map(|(i, name)| score(query, name).saturating_sub(if i == 0 { 0 } else { 5 }))
        .max()
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_typing_mistakes() {
        assert_eq!(mistakes("brave", "brave"), 0);
        assert_eq!(mistakes("brvae", "brave"), 1); // swapped
        assert_eq!(mistakes("brav", "brave"), 1); // missing
        assert_eq!(mistakes("braave", "brave"), 1); // extra
        assert_eq!(mistakes("grave", "brave"), 1); // wrong
        assert_eq!(mistakes("", "abc"), 3);
    }

    #[test]
    fn stronger_matches_rank_higher() {
        let prefix = score("pd", "PDF Reader");
        let word = score("rea", "PDF Reader");
        let inside = score("ead", "PDF Reader");
        let typo = score("raeder", "PDF Reader");
        assert!(prefix > word && word > inside && inside > typo && typo > 0);
    }

    #[test]
    fn typos_are_forgiven() {
        assert!(score("brvae", "Brave") > 0);
        assert!(score("mial", "Mail") > 0);
        assert!(score("vcl", "VLC") > 0);
        assert!(score("temrinal", "Terminal") > 0);
        assert!(score("tsak", "Task Manager") > 0);
    }

    #[test]
    fn unrelated_queries_do_not_match() {
        assert_eq!(score("xyz", "Brave"), 0);
        assert_eq!(score("qq", "Mail"), 0);
        assert_eq!(score("calculator", "VLC"), 0);
        assert_eq!(score("zz", "PDF Reader"), 0);
    }

    #[test]
    fn empty_query_matches_everything_equally() {
        assert_eq!(score("", "Brave"), score("  ", "VLC"));
        assert!(score("", "Brave") > 0);
    }

    #[test]
    fn other_names_help_but_count_less() {
        // A program's own name finds it too ("qpdf" finds PDF Reader).
        assert!(best_score("qpdf", ["PDF Reader", "qpdfview"]) > 0);
        assert!(best_score("mail", ["Mail", "Mailer"]) > best_score("mail", ["Post", "Mail"]));
    }
}
