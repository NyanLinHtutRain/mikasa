mod common;
use mikasa_core::sidecar::Tool;
use mikasa_engines::pandoc;
use tokio_util::sync::CancellationToken;
#[tokio::test]
#[ignore = "needs sidecars"]
async fn rtf_becomes_html() {
    let (_dir, sidecars) = common::sidecars(&[Tool::Pandoc]);
    let rtf = r"{\rtf1\ansi{\fonttbl\f0 Helvetica;}{\colortbl;\red255\green0\blue0;}\f0\cf1 Hello {\b bold}\par Next\par}";
    let html = pandoc::rtf_to_html(&sidecars, rtf, &CancellationToken::new())
        .await
        .unwrap();
    assert_eq!(
        html.trim(),
        "<p>Hello <strong>bold</strong></p>\n<p>Next</p>"
    );
}
