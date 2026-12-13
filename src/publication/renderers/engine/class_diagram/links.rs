//! PDF hit regions from the native renderer’s retained measured bounds.
use {
    anyhow::{Result, ensure},
    roxmltree::Node,
};

#[derive(Clone, Copy, Debug)]
struct Bounds {
    x:      f64,
    y:      f64,
    width:  f64,
    height: f64,
}

impl Bounds {
    fn subtract(self, other: Self, output: &mut Vec<Self>) {
        let left = self.x.max(other.x);
        let top = self.y.max(other.y);
        let right = (self.x + self.width).min(other.x + other.width);
        let bottom = (self.y + self.height).min(other.y + other.height);
        if left >= right || top >= bottom {
            output.push(self);
            return;
        }
        for (x, y, width, height) in [
            (self.x, self.y, self.width, top - self.y),
            (
                self.x,
                bottom,
                self.width,
                self.y + self.height - bottom,
            ),
            (self.x, top, left - self.x, bottom - top),
            (
                right,
                top,
                self.x + self.width - right,
                bottom - top,
            ),
        ] {
            if width > 0.0 && height > 0.0 {
                output.push(Self { x, y, width, height });
            }
        }
    }
}

fn geometry(anchor: Node<'_, '_>) -> Result<Vec<Bounds>> {
    ensure!(
        !anchor
            .ancestors()
            .any(|node| node.attribute("transform").is_some()),
        "transformed diagram links are unsupported"
    );
    let value = anchor.attribute("data-ouc-hitbox").ok_or_else(|| {
        anyhow::anyhow!("native diagram link requires retained measured bounds")
    })?;
    let mut values = value.split_whitespace().map(str::parse::<f64>);
    let mut next = || -> Result<f64> {
        let value = values.next().ok_or_else(|| {
            anyhow::anyhow!("native diagram link requires four bounds")
        })??;
        ensure!(
            value.is_finite(),
            "nonfinite native diagram link bounds"
        );
        Ok(value)
    };
    let bounds = Bounds {
        x:      next()?,
        y:      next()?,
        width:  next()?,
        height: next()?,
    };
    ensure!(
        values.next().is_none() && bounds.width > 0.0 && bounds.height > 0.0,
        "invalid native diagram link bounds"
    );
    Ok(vec![bounds]) // bounded: one exact region per native link.
}

pub(super) fn typst(svg: &str) -> Result<String> {
    let document = roxmltree::Document::parse(svg)?;
    let mut output = String::new(); // bounded: maximum 1024 link pieces per diagram.
    let mut count = 0;
    for anchor in document.descendants().filter(|n| n.has_tag_name("a")) {
        let Some(destination) = anchor.attribute("href").or_else(|| {
            anchor.attribute(("http://www.w3.org/1999/xlink", "href"))
        }) else {
            continue
        };
        super::svg::safe_link(destination)?;
        let destination = if let Some(label) = destination.strip_prefix('#') {
            ensure!(!label.is_empty(), "empty PDF diagram anchor");
            format!(
                "label({})",
                crate::publication::core::theme::quote(label)
            )
        } else if destination.starts_with("./") ||
            destination.starts_with("../")
        {
            // An artifact beside this PDF, such as another book's chapter. The
            // reader resolves it against the PDF's own location.
            crate::publication::core::theme::quote(destination)
        } else {
            super::validate_external(destination)?;
            crate::publication::core::theme::quote(destination)
        };
        let mut regions = geometry(anchor)?;
        // Native SVG member anchors are siblings of their containing class
        // anchor. Exclude every contained, distinct destination from the class
        // region so PDF viewer annotation ordering cannot hide member links.
        let outer = regions[0];
        for nested in document.descendants().filter(|n| {
            n.has_tag_name("a") && *n != anchor && n.attribute("href").is_some()
        }) {
            if nested.attribute("href") == anchor.attribute("href") {
                continue;
            }
            for exclusion in geometry(nested)? {
                if !(exclusion.x >= outer.x &&
                    exclusion.y >= outer.y &&
                    exclusion.x + exclusion.width <= outer.x + outer.width &&
                    exclusion.y + exclusion.height <= outer.y + outer.height)
                {
                    continue;
                }
                let mut next = Vec::new(); // bounded by the explicit link-piece budget below.
                for region in regions {
                    region.subtract(exclusion, &mut next);
                }
                ensure!(
                    next.len() <= 1024,
                    "diagram link geometry exceeds region budget"
                );
                regions = next;
            }
        }
        for region in regions {
            count += 1;
            ensure!(
                count <= 1024,
                "diagram link geometry exceeds region budget"
            );
            output.push_str(&format!(
                "#place(top + left, dx: ga-scale * {}, dy: ga-scale * \
                 {})[#link({destination})[#box(width: ga-scale * {}, height: \
                 ga-scale * {})[]]]\n",
                region.x, region.y, region.width, region.height
            ));
        }
    }
    Ok(output)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nested_member_targets_own_their_text_region() {
        let svg = r##"<svg xmlns="http://www.w3.org/2000/svg"><a href="#class" data-ouc-hitbox="10 20 100 80"><rect x="10" y="20" width="100" height="80"/><a href="https://example.org/member" data-ouc-hitbox="20 48 70 15"><text x="20" y="60" font-size="12" textLength="70">member</text></a></a></svg>"##;
        let output = typst(svg).unwrap();
        assert_eq!(output.matches("#place(").count(), 5);
        assert_eq!(
            output.matches("#link(label(\"class\"))").count(),
            4
        );
        assert!(output.contains("dx: ga-scale * 20, dy: ga-scale * 48)[#link(\"https://example.org/member\")[#box(width: ga-scale * 70, height: ga-scale * 15)"));
        assert!(
            !output.contains("width: ga-scale * 100, height: ga-scale * 80")
        );
    }

    #[test]
    fn unsupported_or_unresolved_hit_geometry_fails_instead_of_mislinking() {
        for shape in [
            r#"<g transform="translate(10)"><rect width="30" height="20"/></g>"#,
            r#"<text x="0" y="14" font-size="14">unsized</text>"#,
            r#"<circle cx="10" cy="10" r="10"/>"#,
        ] {
            assert!(
                typst(&format!(
                    r##"<svg><a href="#node">{shape}</a></svg>"##
                ))
                .is_err()
            );
        }
        assert!(typst(r#"<svg><a href="other.html"><rect width="30" height="20"/></a></svg>"#).is_err());
    }

    #[test]
    fn relative_artifact_links_stay_relative_to_the_pdf() {
        let output = typst(r#"<svg><a href="./section-book.html#class" data-ouc-hitbox="0 0 30 20"><rect width="30" height="20"/></a></svg>"#).unwrap();
        assert!(output.contains("#link(\"./section-book.html#class\")"));
    }
}

#[cfg(test)]
mod associations {
    #[test]
    fn linked_curves_use_their_exact_sibling_label_not_a_large_path_rectangle()
    {
        let output = super::typst(r##"<svg><g class="link"><a href="#property" data-ouc-hitbox="40 66 90 17.5"><polygon points="0,0 2,3 4,0"/><path d="M0,0 C0,200 300,200 300,0"/></a><text x="40" y="80" textLength="90" font-size="14">relationship</text><text x="300" y="0" font-size="14">1</text></g></svg>"##).unwrap();
        assert_eq!(output.matches("#place(").count(), 1);
        assert!(output.contains("dx: ga-scale * 40, dy: ga-scale * 66"));
        assert!(
            output.contains("width: ga-scale * 90, height: ga-scale * 17.5")
        );
    }
}
