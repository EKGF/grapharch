//! `++ctrl+c++`: keys, when every part is the name of one.
use {
    super::{marks::Marks, page::Edit, prose::Prose},
    grapharch_core::markdown::elements::Element,
};

pub(super) struct Keys;

impl Keys {
    /// Keys that are held while another one is pressed.
    const HELD: [(&str, &str); 14] = [
        ("ctrl", "Ctrl"),
        ("control", "Ctrl"),
        ("alt", "Alt"),
        ("altgr", "AltGr"),
        ("shift", "Shift"),
        ("cmd", "Cmd"),
        ("command", "Cmd"),
        ("option", "Option"),
        ("opt", "Option"),
        ("win", "Win"),
        ("windows", "Win"),
        ("meta", "Meta"),
        ("super", "Super"),
        ("fn", "Fn"),
    ];
    const OTHERS: [(&str, &str); 45] = [
        ("enter", "Enter"),
        ("return", "Return"),
        ("tab", "Tab"),
        ("esc", "Esc"),
        ("escape", "Esc"),
        ("space", "Space"),
        ("spacebar", "Space"),
        ("backspace", "Backspace"),
        ("del", "Delete"),
        ("delete", "Delete"),
        ("ins", "Insert"),
        ("insert", "Insert"),
        ("home", "Home"),
        ("end", "End"),
        ("page-up", "Page Up"),
        ("pageup", "Page Up"),
        ("page-down", "Page Down"),
        ("pagedown", "Page Down"),
        ("up", "↑"),
        ("down", "↓"),
        ("left", "←"),
        ("right", "→"),
        ("arrow-up", "↑"),
        ("arrow-down", "↓"),
        ("arrow-left", "←"),
        ("arrow-right", "→"),
        ("caps-lock", "Caps Lock"),
        ("num-lock", "Num Lock"),
        ("scroll-lock", "Scroll Lock"),
        ("print-screen", "Print Screen"),
        ("pause", "Pause"),
        ("menu", "Menu"),
        ("plus", "+"),
        ("minus", "-"),
        ("equal", "="),
        ("comma", ","),
        ("period", "."),
        ("dot", "."),
        ("slash", "/"),
        ("backslash", "&#92;"),
        ("semicolon", ";"),
        ("colon", ":"),
        ("quote", "&#39;"),
        ("backtick", "&#96;"),
        ("grave", "&#96;"),
    ];

    pub(super) fn edits(prose: &Prose<'_>) -> Vec<Edit> {
        let mut edits = Vec::new(); // bounded: one page.
        for run in &prose.runs {
            let text = prose.text(run);
            let mut from = 0;
            while let Some(found) = text[from..].find("++") {
                let at = from + found;
                from = at + 2;
                let start = run.range.start + at;
                let before = prose.before(start);
                if before == Some('\\') || !Marks::starts(before) {
                    continue;
                }
                let Some(length) = text[from..].find("++") else {
                    continue;
                };
                let end = start + 4 + length;
                if !Marks::ends(prose.after(end)) ||
                    prose.after(end) == Some('+')
                {
                    continue;
                }
                if let Some(keys) = Self::markdown(&text[from..from + length]) {
                    edits.push(Edit::new(start..end, keys));
                    from += length + 2;
                }
            }
        }
        edits
    }

    fn markdown(names: &str) -> Option<String> {
        let parts: Vec<&str> = names.split('+').collect(); // bounded: one run.
        let last = parts.len().checked_sub(1)?;
        let mut keys = Vec::with_capacity(parts.len()); // bounded: as above.
        for (index, part) in parts.iter().enumerate() {
            let name = part.to_ascii_lowercase();
            let held = Self::among(&Self::HELD, &name);
            let key = match held {
                Some(key) => key.to_owned(),
                None if index < last && index == 0 => return None,
                None => Self::other(&name, last > 0)?,
            };
            keys.push(Element::Key.markdown(&key));
        }
        Some(keys.join("+"))
    }

    fn among(
        names: &[(&str, &'static str)],
        name: &str,
    ) -> Option<&'static str> {
        names
            .iter()
            .find(|(known, _)| *known == name)
            .map(|(_, shown)| *shown)
    }

    /// A key that is not held. A letter alone is no key: `++i++` is code.
    fn other(name: &str, combined: bool) -> Option<String> {
        if let Some(shown) = Self::among(&Self::OTHERS, name) {
            return Some(shown.to_owned());
        }
        if let Some(number) = name.strip_prefix('f') &&
            number.parse::<u8>().is_ok_and(|n| (1..=24).contains(&n)) &&
            !number.starts_with(['0', '+'])
        {
            return Some(format!("F{number}"));
        }
        let mut characters = name.chars();
        let single = characters.next()?;
        (combined &&
            characters.next().is_none() &&
            single.is_ascii_alphanumeric())
        .then(|| single.to_ascii_uppercase().to_string())
    }
}
