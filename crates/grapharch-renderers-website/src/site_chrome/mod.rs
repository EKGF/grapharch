//! Source-owned website chrome selected by the pinned profile: opt-outs for
//! generated regions, an authored footer, theme tokens and the status band.
mod brand_mark;
mod chrome_sources;
mod decorations;
mod edge_anchor;
mod family_menu;
mod favicon;
mod flag;
mod footer;
mod footer_frame;
mod footer_group;
mod footer_license;
mod footer_link;
mod footer_markdown;
mod footer_notes;
mod identity;
mod mark_image;
mod options;
mod organization_row;
mod screen_rules;
mod screen_value;
mod social;
mod status_band;
mod theme_tokens;
mod umbrella;
mod umbrella_error;

pub(super) use {
    chrome_sources::ChromeSources,
    decorations::Decorations,
    family_menu::FamilyMenu,
    favicon::Favicon,
    footer::SiteFooter,
    footer_frame::FooterFrame,
    footer_group::FooterGroup,
    footer_notes::FooterNotes,
    identity::SiteIdentity,
    options::Options,
    organization_row::ParentStrip,
    social::SocialLinks,
    status_band::StatusBand,
    theme_tokens::ThemeTokens,
    umbrella::Umbrella,
};

pub(super) async fn mkdocs_heading_anchors(
    plan: &grapharch_render_engine::model::Plan,
) -> anyhow::Result<bool> {
    flag::Flag::new("mkdocsHeadingAnchors", false)
        .read(plan, &plan.profile)
        .await
}
