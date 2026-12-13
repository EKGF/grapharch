//! Embedded fonts and images in SVG styles, and the URLs that stay refused.
use crate::publication::core::image_assets::validate;

fn styled(css: &str) -> String {
    format!("<svg xmlns='http://www.w3.org/2000/svg'><style>{css}</style><text>x</text></svg>")
}

#[test]
fn embedded_fonts_and_images_are_accepted() {
    for css in [
        "@font-face{font-family:A;src:url(\"data:application/font-woff2;\
         charset=utf-8;base64,d09GMgABAA==\") format(\"woff2\")}",
        "@font-face{font-family:B;src:url('data:font/woff;base64,d09GRgAB')}",
        ".a{background:url(data:image/png;base64,iVBORw0KGgo=)}",
        ".b{fill:url(#gradient)}",
    ] {
        validate(styled(css).as_bytes(), "image/svg+xml")
            .unwrap_or_else(|error| panic!("{css}: {error}"));
    }
}

#[test]
fn other_urls_stay_refused() {
    for css in [
        "@font-face{src:url(https://fonts.example/a.woff2)}",
        ".a{background:url(data:text/html;base64,PGI+)}",
        ".a{background:url(data:image/svg+xml;base64,PHN2Zz4=)}",
        ".a{background:url(data:font/woff2,notbase64)}",
        "@import url(data:font/woff2;base64,AAAA);",
        ".a{background:url(\"data:font/woff2;base64,AA\\41 A\")}",
    ] {
        assert!(
            validate(styled(css).as_bytes(), "image/svg+xml").is_err(),
            "{css}"
        );
    }
}

#[test]
fn lenient_styles_drop_only_external_rules() {
    use crate::publication::core::svg_css::LenientStyles;
    let svg = styled(
        "@import url(https://fonts.example/a.css);\
         .a{fill:red}\
         @font-face{font-family:C;src:url(https://fonts.example/c.woff2)}\
         .b{fill:url(#gradient)}",
    );
    assert!(validate(svg.as_bytes(), "image/svg+xml").is_err());
    let lenient = LenientStyles::apply(svg.as_bytes()).unwrap();
    assert_eq!(lenient.dropped(), 2);
    let kept = String::from_utf8(lenient.into_bytes()).unwrap();
    assert!(kept.contains(".a{fill:red}") && kept.contains("url(#gradient)"));
    assert!(!kept.contains("fonts.example"), "{kept}");
    validate(kept.as_bytes(), "image/svg+xml").unwrap();
    let cdata = "<svg xmlns='http://www.w3.org/2000/svg'><STYLE \
                 type='text/css'><![CDATA[.a{background:url('http://x.example/i.png')} \
                 .c{fill:blue}]]></STYLE><text>x</text></svg>";
    let lenient = LenientStyles::apply(cdata.as_bytes()).unwrap();
    assert_eq!(lenient.dropped(), 1);
    let kept = String::from_utf8(lenient.into_bytes()).unwrap();
    assert!(kept.contains("<![CDATA[") && kept.contains(".c{fill:blue}"));
    validate(kept.as_bytes(), "image/svg+xml").unwrap();
    let clean = styled(".a{fill:red}");
    assert_eq!(
        LenientStyles::apply(clean.as_bytes()).unwrap().dropped(),
        0
    );
}
