use super::{Setup, setup};
use mikasa_core::detect::inspect;
use mikasa_core::jobs::JobStatus;
use mikasa_core::operations::{OptionValue, OptionValues};
use mikasa_core::settings::Settings;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
impl Setup {
    /// A PDF named `name` whose pages read "Page 1" to "Page <pages>".
    fn named_pdf(&self, name: &str, pages: u32) -> PathBuf {
        let path = self.path(name);
        fs::rename(self.pdf(pages), &path).unwrap();
        path
    }
    async fn run(
        &mut self,
        operation: &str,
        inputs: &[&Path],
        options: OptionValues,
    ) -> Vec<PathBuf> {
        let files = inputs.iter().map(|input| inspect(input)).collect();
        let settings = Arc::new(Settings::default());
        let ids = self
            .runner
            .start(operation, files, options, settings, None)
            .unwrap();
        assert_eq!(ids.len(), 1);
        let job = self.next(JobStatus::Done).await;
        assert_eq!(job.status, JobStatus::Done, "{:?}", job.error);
        job.output.unwrap().files
    }
    fn texts(&self, pdf: &Path) -> Vec<String> {
        self.pages(pdf).into_iter().map(|(text, _)| text).collect()
    }
}
fn order(indexes: &[u32]) -> OptionValues {
    let mut options = OptionValues::default();
    options.insert("order", OptionValue::Order(indexes.to_vec()));
    options
}
fn split_by(mode: &str, extra: Option<(&str, OptionValue)>) -> OptionValues {
    let mut options = OptionValues::default();
    options.insert("splitBy", OptionValue::Text(mode.into()));
    if let Some((key, value)) = extra {
        options.insert(key, value);
    }
    options
}
fn page_texts(pages: &[u32]) -> Vec<String> {
    pages.iter().map(|page| format!("Page {page}")).collect()
}
#[tokio::test]
#[ignore = "needs sidecars"]
async fn merge_joins_the_pdfs_in_the_chosen_order() {
    let mut setup = setup();
    let a = setup.named_pdf("a.pdf", 2);
    let b = setup.named_pdf("b.pdf", 3);
    let files = setup.run("pdf.merge", &[&a, &b], order(&[1, 0])).await;
    assert_eq!(files, [setup.path("b-merged.pdf")]);
    assert_eq!(setup.texts(&files[0]), page_texts(&[1, 2, 3, 1, 2]));
    let files = setup.run("pdf.merge", &[&a, &b], order(&[0, 1])).await;
    assert_eq!(files, [setup.path("a-merged.pdf")]);
    assert_eq!(setup.texts(&files[0]), page_texts(&[1, 2, 1, 2, 3]));
}
#[tokio::test]
#[ignore = "needs sidecars"]
async fn merge_asks_for_the_password_of_a_protected_pdf() {
    let mut setup = setup();
    let plain = setup.named_pdf("plain.pdf", 1);
    let locked = setup.lock(&setup.pdf(2), "secret");
    let files = vec![inspect(&plain), inspect(&locked)];
    let settings = Arc::new(Settings::default());
    let ids = setup
        .runner
        .start("pdf.merge", files, order(&[0, 1]), settings, None)
        .unwrap();
    setup.next(JobStatus::WaitingForPassword).await;
    setup.runner.answer_password(ids[0], "secret".into());
    let job = setup.next(JobStatus::Done).await;
    assert_eq!(job.status, JobStatus::Done, "{:?}", job.error);
    let merged = &job.output.unwrap().files[0];
    assert_eq!(setup.texts(merged), page_texts(&[1, 1, 2]));
}
#[tokio::test]
#[ignore = "needs sidecars"]
async fn split_writes_one_file_per_page() {
    let mut setup = setup();
    let pdf = setup.pdf(3);
    let files = setup
        .run("pdf.split", &[&pdf], split_by("each", None))
        .await;
    let names = ["doc-part1.pdf", "doc-part2.pdf", "doc-part3.pdf"];
    assert_eq!(files, names.map(|name| setup.path(name)));
    for (page, file) in (1..).zip(&files) {
        assert_eq!(setup.texts(file), page_texts(&[page]));
    }
}
#[tokio::test]
#[ignore = "needs sidecars"]
async fn split_writes_one_file_per_page_range() {
    let mut setup = setup();
    let pdf = setup.pdf(5);
    let ranges = OptionValue::Text("1-2, 4, 3-end".into());
    let options = split_by("ranges", Some(("pageRanges", ranges)));
    let files = setup.run("pdf.split", &[&pdf], options).await;
    assert_eq!(files.len(), 3);
    assert_eq!(setup.texts(&files[0]), page_texts(&[1, 2]));
    assert_eq!(setup.texts(&files[1]), page_texts(&[4]));
    assert_eq!(setup.texts(&files[2]), page_texts(&[3, 4, 5]));
}
#[tokio::test]
#[ignore = "needs sidecars"]
async fn split_writes_every_n_pages() {
    let mut setup = setup();
    let pdf = setup.pdf(5);
    let size = OptionValue::Number(2.0);
    let options = split_by("every", Some(("pagesPerFile", size)));
    let files = setup.run("pdf.split", &[&pdf], options).await;
    assert_eq!(files.len(), 3);
    assert_eq!(setup.texts(&files[0]), page_texts(&[1, 2]));
    assert_eq!(setup.texts(&files[1]), page_texts(&[3, 4]));
    assert_eq!(setup.texts(&files[2]), page_texts(&[5]));
}
