use std::time::{Duration, Instant};

use mikasa_clean::{Input, Options, clean};

const BLOCK: &str = "<div style=\"color:#eee;background:#111\"><p class=\"x\"><span style=\"font-size:15px\">Some <b>styled</b> text&nbsp;with&#8203; noise</span> and a <a href=\"https://example.com\">link</a>.</p><ul><li><span>one</span></li><li>two</li></ul></div>";

#[test]
#[cfg_attr(debug_assertions, ignore = "timing needs a release build")]
fn cleans_100_kb_of_html_within_the_budget() {
    let html = BLOCK.repeat(100 * 1024 / BLOCK.len() + 1);
    assert!(html.len() >= 100 * 1024);
    clean(Input::Html(html.clone()), &Options::default());
    let start = Instant::now();
    let output = clean(Input::Html(html), &Options::default());
    let elapsed = start.elapsed();
    assert!(output.text.contains("styled"));
    assert!(elapsed < Duration::from_millis(50), "took {elapsed:?}");
}
