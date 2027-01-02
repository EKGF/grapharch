//! Formulas between dollar signs or `\(` and `\)`, whose signs are no
//! notation.
use {super::prose::Prose, std::ops::Range};

/// The formulas of a page, in order.
pub(super) fn ranges(prose: &Prose<'_>) -> Vec<Range<usize>> {
    let source = prose.source;
    let mut found = Vec::new(); // bounded: one page.
    let mut signs: Vec<(usize, usize, usize)> = Vec::new(); // bounded: as above.
    for run in &prose.runs {
        let text = prose.text(run);
        let mut from = 0;
        while let Some(at) = text[from..].find('$') {
            let at = from + at;
            let width = text[at..].bytes().take_while(|b| *b == b'$').count();
            if prose.before(run.range.start + at) != Some('\\') {
                signs.push((run.range.start + at, width, run.leaf));
            }
            from = at + width;
        }
    }
    let mut index = 0;
    while index + 1 < signs.len() {
        let (start, width, leaf) = signs[index];
        let after = source[start + width..].chars().next();
        let end = signs[index + 1..]
            .iter()
            .position(|&(end, other, there)| {
                there == leaf &&
                    other == width &&
                    (width == 2 ||
                        (after.is_some_and(|ch| !ch.is_whitespace()) &&
                            prose.before(end).is_some_and(|ch| {
                                !ch.is_whitespace()
                            }) &&
                            !prose.after(end + width).is_some_and(
                                |ch| ch.is_alphanumeric(),
                            )))
            })
            .map(|offset| index + 1 + offset);
        match end {
            Some(end) if width <= 2 => {
                found.push(start..signs[end].0 + width);
                index = end + 1;
            },
            _ => index += 1,
        }
    }
    for (open, close) in [("\\(", "\\)"), ("\\[", "\\]")] {
        let mut from = 0;
        while let Some(at) = source[from..].find(open) {
            let start = from + at;
            let rest = &source[start + 2..];
            let paragraph = rest.find("\n\n").unwrap_or(rest.len());
            let Some(length) = rest[..paragraph].find(close) else {
                from = start + 2;
                continue;
            };
            found.push(start..start + 4 + length);
            from = start + 4 + length;
        }
    }
    found.sort_by_key(|range| range.start);
    found
}
