//! Flathub descriptions use a little HTML (`<p>`, `<ul>`, `<li>`, `<em>`,
//! `<code>`). App Center shows plain paragraphs, and list items as "• ".

/// The description as paragraphs of plain text.
pub fn paragraphs(html: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut current = String::new();
    let mut rest = html;
    let flush = |current: &mut String, out: &mut Vec<String>| {
        let words = current.split_whitespace().collect::<Vec<_>>().join(" ");
        if !words.is_empty() {
            out.push(words);
        }
        current.clear();
    };
    while let Some(start) = rest.find('<') {
        current.push_str(&rest[..start]);
        let Some(end) = rest[start..].find('>') else {
            rest = "";
            break;
        };
        let tag = rest[start + 1..start + end]
            .trim_start_matches('/')
            .split_whitespace()
            .next()
            .unwrap_or("")
            .to_ascii_lowercase();
        match tag.as_str() {
            "p" | "ul" | "ol" | "br" => flush(&mut current, &mut out),
            "li" => {
                flush(&mut current, &mut out);
                if !rest[start + 1..].starts_with('/') {
                    current.push_str("• ");
                }
            }
            _ => {}
        }
        rest = &rest[start + end + 1..];
    }
    current.push_str(rest);
    flush(&mut current, &mut out);
    out.into_iter()
        .filter(|p| p != "•")
        .map(|p| unescape(&p))
        .collect()
}

fn unescape(s: &str) -> String {
    s.replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&apos;", "'")
        .replace("&amp;", "&")
}

/// Bytes as people read them: "1.9 MB", "1.1 GB".
pub fn size(bytes: u64) -> String {
    const MB: f64 = 1000.0 * 1000.0;
    let b = bytes as f64;
    if b >= 1000.0 * MB {
        format!("{:.1} GB", b / (1000.0 * MB))
    } else if b >= MB {
        format!("{:.1} MB", b / MB)
    } else {
        format!("{} kB", (bytes / 1000).max(1))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paragraphs_and_list_items() {
        let html = "<p>\n  Calculator solves   equations.\n</p>\n<ul><li>Logs</li><li>Primes &amp; more</li></ul><p>End</p>";
        assert_eq!(
            paragraphs(html),
            vec![
                "Calculator solves equations.",
                "• Logs",
                "• Primes & more",
                "End"
            ]
        );
        assert_eq!(paragraphs("Plain text"), vec!["Plain text"]);
    }

    #[test]
    fn sizes() {
        assert_eq!(size(1_955_737), "2.0 MB");
        assert_eq!(size(1_118_895_616), "1.1 GB");
        assert_eq!(size(500), "1 kB");
    }
}
