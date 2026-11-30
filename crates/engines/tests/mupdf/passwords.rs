use super::{Setup, setup};
use mikasa_core::errors::OpError;
use mikasa_core::jobs::JobStatus;
use mikasa_core::operations::{OptionValue, OptionValues};
use mikasa_core::sidecar::Tool;
use mikasa_engines::mupdf;
use std::path::{Path, PathBuf};
use std::process::Command;
use tokio_util::sync::CancellationToken;

impl Setup {
    async fn finish(&mut self, operation: &str, input: &Path, options: OptionValues) -> PathBuf {
        self.start_operation(operation, input, options);
        let job = self.next(JobStatus::Done).await;
        assert_eq!(job.status, JobStatus::Done, "{:?}", job.error);
        job.output.unwrap().files.remove(0)
    }

    /// The text of `pdf` opened with `password`, or `None` when mutool cannot open it.
    fn text_with(&self, pdf: &Path, password: Option<&str>) -> Option<String> {
        let mut command = Command::new(self.sidecars.path(Tool::Mutool));
        command.arg("draw");
        if let Some(password) = password {
            command.args(["-p", password]);
        }
        let output = command.args(["-F", "txt"]).arg(pdf).output().unwrap();
        let text = String::from_utf8(output.stdout).unwrap();
        (output.status.success() && text.contains("Page 1")).then_some(text)
    }

    fn encryption(&self, pdf: &Path, password: &str) -> String {
        let pdf = pdf.to_str().unwrap();
        self.mutool_output(&["show", "-p", password, pdf, "trailer/Encrypt"])
    }
}

fn values(entries: &[(&str, OptionValue)]) -> OptionValues {
    let mut options = OptionValues::default();
    for (key, value) in entries {
        options.insert(*key, value.clone());
    }
    options
}

fn text(value: &str) -> OptionValue {
    OptionValue::Text(value.into())
}

#[tokio::test]
#[ignore = "needs sidecars"]
async fn protected_output_needs_the_open_password() {
    let mut setup = setup();
    let pdf = setup.pdf(2);
    let chosen = values(&[("password", text("secret"))]);
    let protected = setup.finish("pdf.protect", &pdf, chosen).await;
    assert_eq!(protected, setup.path("doc-protected.pdf"));
    assert_eq!(setup.text_with(&protected, None), None);
    assert_eq!(setup.text_with(&protected, Some("wrong")), None);
    assert!(setup.text_with(&protected, Some("secret")).is_some());
    assert!(
        setup
            .encryption(&protected, "secret")
            .contains("/CFM /AESV3")
    );
    let cancel = CancellationToken::new();
    let count = mupdf::page_count(&setup.sidecars, &protected, &cancel).await;
    assert!(matches!(count, Err(OpError::PasswordRequired)));
}

#[tokio::test]
#[ignore = "needs sidecars"]
async fn owner_password_restricts_printing_and_copying() {
    let mut setup = setup();
    let pdf = setup.pdf(1);
    let chosen = values(&[
        ("password", text("open")),
        ("restrict", OptionValue::Bool(true)),
        ("ownerPassword", text("owner")),
        ("allowPrinting", OptionValue::Bool(false)),
        ("allowCopying", OptionValue::Bool(false)),
    ]);
    let protected = setup.finish("pdf.protect", &pdf, chosen).await;
    assert!(setup.text_with(&protected, Some("open")).is_some());
    assert!(setup.text_with(&protected, Some("owner")).is_some());
    assert!(setup.encryption(&protected, "owner").contains("/P -2072"));
}

#[tokio::test]
#[ignore = "needs sidecars"]
async fn unprotected_output_opens_without_a_password() {
    let mut setup = setup();
    let locked = setup.lock(&setup.pdf(2), "secret");
    let chosen = values(&[("password", text("secret"))]);
    let unprotected = setup.finish("pdf.unprotect", &locked, chosen).await;
    assert_eq!(unprotected, setup.path("locked-unprotected.pdf"));
    let opened = setup.text_with(&unprotected, None).unwrap();
    assert!(opened.contains("Page 2"), "{opened}");
}

#[tokio::test]
#[ignore = "needs sidecars"]
async fn unprotect_with_a_wrong_password_asks_again() {
    let mut setup = setup();
    let locked = setup.lock(&setup.pdf(1), "secret");
    let chosen = values(&[("password", text("wrong"))]);
    let id = setup.start_operation("pdf.unprotect", &locked, chosen);
    let asked = setup.next(JobStatus::WaitingForPassword).await;
    let wrong = OpError::WrongPassword.message();
    assert_eq!(asked.password_prompt.as_deref(), Some(wrong.as_str()));
    setup.runner.answer_password(id, "still wrong".into());
    setup.next(JobStatus::WaitingForPassword).await;
    setup.runner.answer_password(id, "secret".into());
    let job = setup.next(JobStatus::Done).await;
    assert_eq!(job.status, JobStatus::Done, "{:?}", job.error);
    let unprotected = &job.output.unwrap().files[0];
    assert!(setup.text_with(unprotected, None).is_some());
}
