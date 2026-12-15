//! Raster previews generated from resolved publication titles.
use {
    crate::markup::html_escape as esc,
    anyhow::{Result, anyhow, ensure},
    resvg::{tiny_skia, usvg},
    sha2::{Digest, Sha256},
    std::path::Path,
};

const DIRECTORY: &str = "social-cards";
const WIDTH: u32 = 1200;
const HEIGHT: u32 = 630;
const MAX_BYTES: usize = 300_000;

/// Whether the path belongs to the generated social-card directory.
pub fn owns(path: &str) -> bool { path.split('/').next() == Some(DIRECTORY) }

/// Write a bounded social preview and return its Open Graph metadata.
pub async fn write(
    stage: &Path,
    base: &url::Url,
    project: &str,
    title: &str,
    files: &mut Vec<String>,
) -> Result<String> {
    let svg = artwork(project, title);
    let path = format!(
        "{DIRECTORY}/{}.png",
        hex::encode(Sha256::digest(svg.as_bytes()))
    );
    if !files.contains(&path) {
        let png =
            tokio::task::spawn_blocking(move || rasterize(&svg)).await??;
        async_fs_io::ensure_dir(stage.join(DIRECTORY)).await?;
        async_fs_io::write_bytes(stage.join(&path), &png).await?;
        files.push(path.clone());
    }
    let url = esc(base.join(&path)?.as_str());
    let alt = esc(title);
    Ok(format!(
        "<meta property=\"og:image\" content=\"{url}\"><meta \
         property=\"og:image:type\" content=\"image/png\"><meta \
         property=\"og:image:width\" content=\"{WIDTH}\"><meta \
         property=\"og:image:height\" content=\"{HEIGHT}\"><meta \
         property=\"og:image:alt\" content=\"{alt}\">"
    ))
}

fn rasterize(svg: &str) -> Result<Vec<u8>> {
    let options = usvg::Options::default();
    let fonts = usvg::FontdbResolver::new(|| {
        let mut database = usvg::fontdb::Database::new();
        database.load_font_data(
            grapharch_core::fonts::LIBERATION_SANS_BOLD.to_vec(),
        );
        database
    });
    let resolvers = usvg::Resolvers { font: &fonts, ..Default::default() };
    let tree = usvg::Tree::from_str(svg, &options, &resolvers)?;
    let mut image = tiny_skia::Pixmap::new(WIDTH, HEIGHT)
        .ok_or_else(|| anyhow!("could not allocate social card"))?;
    resvg::render(
        &tree,
        tiny_skia::Transform::identity(),
        &mut image.as_mut(),
    );
    let png = image.encode_png()?;
    ensure!(
        png.len() < MAX_BYTES,
        "social card exceeds its {MAX_BYTES}-byte preview budget"
    );
    Ok(png)
}

fn artwork(project: &str, title: &str) -> String {
    let project = clipped(project, 30);
    let title = clipped(title, 64);
    let rows = (title.chars().count() > 28)
        .then(|| {
            // Choose the word boundary nearest the middle.
            title
                .match_indices(' ')
                .min_by_key(|(index, _)| {
                    title[..*index]
                        .chars()
                        .count()
                        .abs_diff(title.chars().count() / 2)
                })
                .map(|(index, _)| (&title[..index], &title[index + 1..]))
        })
        .flatten();
    let (first, second) = rows.unwrap_or((&title, ""));
    let font_size = (930 /
        first.chars().count().max(second.chars().count()).max(1))
    .clamp(14, 76);
    let project = esc(&project);
    let first = esc(first);
    let second = esc(second);
    format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="{WIDTH}" height="{HEIGHT}">
<rect width="{WIDTH}" height="{HEIGHT}" fill="#102438"/>
<path d="M 0 0 H 1200 V 12 H 0 Z" fill="#65dcc6"/>
<g fill="none" stroke="#30536a" stroke-width="3">
  <path d="M 920 630 L 1000 482 L 1128 518 L 1200 385 M 1000 482 L 1096 386 L 1128 518 L 1184 630"/>
</g>
<g fill="#65dcc6">
  <circle cx="1000" cy="482" r="8"/><circle cx="1096" cy="386" r="6"/>
  <circle cx="1128" cy="518" r="10"/>
</g>
<g font-family="Liberation Sans" font-weight="bold">
  <text x="96" y="164" fill="#8ce8d6" font-size="32">{project}</text>
  <path d="M 96 207 H 160" stroke="#65dcc6" stroke-width="4"/>
  <text x="96" y="326" fill="#f7fbff" font-size="{font_size}">{first}</text>
  <text x="96" y="417" fill="#f7fbff" font-size="{font_size}">{second}</text>
</g>
</svg>"##
    )
}

fn clipped(value: &str, limit: usize) -> String {
    let mut chars = value.split_whitespace().flat_map(|word| {
        word.chars()
            .filter(|c| {
                !c.is_control() && !matches!(c, '\u{fffe}' | '\u{ffff}')
            })
            .chain(std::iter::once(' '))
    });
    let mut text: String = chars.by_ref().take(limit).collect();
    if chars.any(|c| c != ' ') {
        text.pop();
        text.push('…');
    }
    text.truncate(text.trim_end().len());
    text
}
