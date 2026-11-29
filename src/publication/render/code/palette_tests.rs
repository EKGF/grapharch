//! General-purpose language colours must be distinct, not muted raw-theme
//! colours.
use {
    super::{html, runs, typst},
    syntect::highlighting::Color,
};

fn luminance(color: Color) -> f64 {
    let linear = |c: u8| {
        let c = f64::from(c) / 255.0;
        if c <= 0.04045 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * linear(color.r) +
        0.7152 * linear(color.g) +
        0.0722 * linear(color.b)
}

#[test]
fn functions_and_commands_use_a_saturated_blue_in_both_outputs() {
    for (language, source, name) in [
        (
            "python",
            "def greet():\n    return \"hello\"\n",
            "greet",
        ),
        ("bash", "npm install grapharch\n", "npm"),
        ("bash", "dotenvage dump --make\n", "dotenvage"),
        (
            "javascript",
            "function greet() { return \"hello\"; }\n",
            "greet",
        ),
    ] {
        let mut named = None;
        runs(source, language, |text, color| {
            if text.contains(name) {
                named = Some(color);
            }
        })
        .unwrap();
        let color = named.expect("named function or command");
        let high = color.r.max(color.g).max(color.b);
        let low = color.r.min(color.g).min(color.b);
        let saturation = f64::from(high - low) / f64::from(high);
        assert!(
            color.b > color.g && color.g > color.r && saturation >= 0.85,
            "{language} function colour should be a vivid blue: {color:?}"
        );
        let ink = Color { r: 24, g: 43, b: 53, a: 255 };
        let contrast = (luminance(color) + 0.05) / (luminance(ink) + 0.05);
        assert!(
            contrast >= 2.5,
            "{language} blue is too close to plain text: {contrast}"
        );
        let hex = format!("#{:02x}{:02x}{:02x}", color.r, color.g, color.b);
        assert!(html(source, language).unwrap().contains(&hex));
        assert!(typst(source, language).unwrap().contains(&hex));
    }
}

#[test]
fn rustdoc_fence_attributes_keep_rust_highlighting() {
    let source = "use dotenvage::EnvLoader;\nfn main() {\n    let value = \
                  \"hello\"; // comment\n}\n";
    let mut plain = Vec::new();
    runs(source, "rust", |text, color| {
        plain.push((text.to_owned(), color))
    })
    .unwrap();
    assert!(plain.len() > 3, "plain Rust must be highlighted");
    for language in [
        "rust,no_run",
        "rust,ignore",
        "rust,should_panic",
        "rust,edition2024,no_run",
    ] {
        let mut annotated = Vec::new();
        runs(source, language, |text, color| {
            annotated.push((text.to_owned(), color))
        })
        .unwrap();
        assert_eq!(
            annotated, plain,
            "Rustdoc hints must not disable {language} highlighting"
        );
        assert_eq!(
            typst(source, language).unwrap(),
            typst(source, "rust").unwrap()
        );
        let html = html(source, language).unwrap();
        for (_, color) in &plain {
            assert!(html.contains(&format!(
                "#{:02x}{:02x}{:02x}",
                color.r, color.g, color.b
            )));
        }
    }
}
