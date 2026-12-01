use mikasa_core::errors::OpError;
use mikasa_core::jobs::JobContext;
use mikasa_core::sidecar::{Sidecars, Tool};
use std::ffi::OsString;
use std::path::Path;
use tokio_util::sync::CancellationToken;

const BAD_PASSWORD: &str = "cannot authenticate password";
const PAGE_PREFIX: &str = "<page pagenum=\"";

/// A PDF and the password that opens it, run through `mutool`.
pub(crate) struct Document<'a> {
    sidecars: &'a Sidecars,
    cancel: &'a CancellationToken,
    path: &'a Path,
    password: Option<String>,
}

impl<'a> Document<'a> {
    pub(super) fn new(
        sidecars: &'a Sidecars,
        cancel: &'a CancellationToken,
        path: &'a Path,
    ) -> Self {
        Self {
            sidecars,
            cancel,
            path,
            password: None,
        }
    }

    /// Opens `path` for a job and returns its page count, asking for a password until one works.
    pub(crate) async fn open(ctx: &'a JobContext, path: &'a Path) -> Result<(Self, u32), OpError> {
        Self::open_with(ctx, path, None).await
    }

    /// Like [`Document::open`], trying `password` first.
    pub(super) async fn open_with(
        ctx: &'a JobContext,
        path: &'a Path,
        password: Option<String>,
    ) -> Result<(Self, u32), OpError> {
        let mut document = Self::new(ctx.sidecars(), ctx.cancel_token(), path);
        document.password = password;
        loop {
            match document.page_count().await {
                Ok(count) => return Ok((document, count)),
                Err(error @ (OpError::PasswordRequired | OpError::WrongPassword)) => {
                    let password = ctx.ask_password(error.message()).await;
                    document.password = Some(password.ok_or(OpError::Cancelled)?);
                }
                Err(error) => return Err(error),
            }
        }
    }

    pub(super) async fn page_count(&self) -> Result<u32, OpError> {
        let mut last = None;
        let mut on_line = |line: &str| {
            if let Some(number) = page_number(line) {
                last = Some(number);
            }
        };
        let args = vec![self.path.into(), "N".into()];
        self.run("pages", args, Some(&mut on_line)).await?;
        last.ok_or_else(|| super::failed("mutool listed no pages"))
    }

    /// Runs `mutool <command> [-p password] <args>`; the document path goes in `args`.
    pub(super) async fn run(
        &self,
        command: &str,
        args: Vec<OsString>,
        on_line: Option<&mut (dyn FnMut(&str) + Send)>,
    ) -> Result<(), OpError> {
        let mut all: Vec<OsString> = vec![command.into()];
        if let Some(password) = &self.password {
            all.extend(["-p".into(), password.into()]);
        }
        all.extend(args);
        self.mutool(&all, on_line).await
    }

    /// Runs the JavaScript file `script` on the document; it gets the path, `args`, then the password.
    pub(crate) async fn run_script(
        &self,
        script: &Path,
        args: Vec<OsString>,
        on_line: Option<&mut (dyn FnMut(&str) + Send)>,
    ) -> Result<(), OpError> {
        let mut all: Vec<OsString> = vec!["run".into(), script.into(), self.path.into()];
        all.extend(args);
        all.extend(self.password.clone().map(OsString::from));
        self.mutool(&all, on_line).await
    }

    async fn mutool(
        &self,
        args: &[OsString],
        on_line: Option<&mut (dyn FnMut(&str) + Send)>,
    ) -> Result<(), OpError> {
        let result = self
            .sidecars
            .run(Tool::Mutool, args, self.cancel, on_line)
            .await;
        match result {
            Err(OpError::EngineFailed { details, .. }) if details.contains(BAD_PASSWORD) => {
                Err(if self.password.is_some() {
                    OpError::WrongPassword
                } else {
                    OpError::PasswordRequired
                })
            }
            Err(error) => Err(super::redact(error, &[self.password().unwrap_or_default()])),
            ok => ok,
        }
    }

    pub(super) fn path(&self) -> &Path {
        self.path
    }
    pub(super) fn password(&self) -> Option<&str> {
        self.password.as_deref()
    }
}

fn page_number(line: &str) -> Option<u32> {
    let rest = line.trim().strip_prefix(PAGE_PREFIX)?;
    rest[..rest.find('"')?].parse().ok()
}

#[cfg(test)]
mod tests {
    use super::page_number;

    #[test]
    fn reads_the_page_number_of_a_pages_line() {
        assert_eq!(page_number("<page pagenum=\"12\">"), Some(12));
        assert_eq!(page_number("<MediaBox l=\"0\" />"), None);
    }
}
