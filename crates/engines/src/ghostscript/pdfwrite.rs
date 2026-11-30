use mikasa_core::errors::OpError;
use mikasa_core::jobs::JobContext;
use mikasa_core::sidecar::Tool;
use std::ffi::OsString;
use std::ops::Range;
use std::path::Path;

const NEEDS_PASSWORD: &str = "requires a password";
const BAD_PASSWORD: &str = "Password did not work";
const PAGES_PREFIX: &str = "Processing pages 1 through ";
const PAGE_PREFIX: &str = "Page ";

/// A PDF that `gs` rewrites with its pdfwrite device, and the password that opens it.
pub(super) struct Source<'a> {
    ctx: &'a JobContext,
    path: &'a Path,
    password: Option<String>,
}

impl<'a> Source<'a> {
    pub(super) fn new(ctx: &'a JobContext, path: &'a Path) -> Self {
        Self {
            ctx,
            path,
            password: None,
        }
    }

    /// Writes the PDF to `output` with `args`, asking for the password until one works.
    /// Page progress fills the `progress` part of the job.
    pub(super) async fn write(
        &mut self,
        args: &[OsString],
        output: &Path,
        progress: Range<f32>,
    ) -> Result<(), OpError> {
        loop {
            match self.run(args, output, progress.clone()).await {
                Err(error @ (OpError::PasswordRequired | OpError::WrongPassword)) => {
                    let password = self.ctx.ask_password(error.message()).await;
                    self.password = Some(password.ok_or(OpError::Cancelled)?);
                }
                result => return result,
            }
        }
    }

    async fn run(
        &self,
        args: &[OsString],
        output: &Path,
        progress: Range<f32>,
    ) -> Result<(), OpError> {
        let flags = [
            "-dBATCH",
            "-dNOPAUSE",
            "-dSAFER",
            "-dPDFSTOPONERROR",
            "-sDEVICE=pdfwrite",
        ];
        let mut all: Vec<OsString> = flags.map(OsString::from).to_vec();
        if let Some(password) = &self.password {
            all.push(format!("-sPDFPassword={password}").into());
        }
        all.push(output_file(output));
        all.extend(args.iter().cloned());
        all.extend(["-f".into(), self.path.into()]);
        let mut total = None;
        let mut on_line = |line: &str| {
            if let Some(done) = pages_done(line, &mut total) {
                let fraction = progress.start + (progress.end - progress.start) * done;
                self.ctx.progress(fraction, None);
            }
        };
        let result = self
            .ctx
            .sidecars()
            .run(Tool::Gs, &all, self.ctx.cancel_token(), Some(&mut on_line))
            .await;
        match result {
            Err(OpError::EngineFailed { details, .. })
                if details.contains(NEEDS_PASSWORD) || details.contains(BAD_PASSWORD) =>
            {
                Err(if self.password.is_some() {
                    OpError::WrongPassword
                } else {
                    OpError::PasswordRequired
                })
            }
            result => result,
        }
    }
}

/// The `-sOutputFile` argument; `gs` reads `%` in it as a page number template.
fn output_file(path: &Path) -> OsString {
    let mut arg = OsString::from("-sOutputFile=");
    match path.to_str() {
        Some(path) => arg.push(path.replace('%', "%%")),
        None => arg.push(path),
    }
    arg
}

/// The fraction of pages done after a `gs` output line, once the page total is known.
fn pages_done(line: &str, total: &mut Option<u32>) -> Option<f32> {
    if let Some(rest) = line.strip_prefix(PAGES_PREFIX) {
        *total = rest.trim_end_matches('.').parse().ok();
        return None;
    }
    let page: u32 = line.strip_prefix(PAGE_PREFIX)?.trim().parse().ok()?;
    let total = (*total)?.max(1);
    Some(page.min(total) as f32 / total as f32)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn page_lines_report_the_fraction_done() {
        let mut total = None;
        assert_eq!(pages_done("Page 1", &mut total), None);
        assert_eq!(
            pages_done("Processing pages 1 through 4.", &mut total),
            None
        );
        assert_eq!(pages_done("Loading font Helvetica", &mut total), None);
        assert_eq!(pages_done("Page 1", &mut total), Some(0.25));
        assert_eq!(pages_done("Page 4", &mut total), Some(1.0));
    }

    #[test]
    fn output_file_escapes_percent_signs() {
        let arg = output_file(Path::new("/tmp/100% done.pdf"));
        assert_eq!(arg, "-sOutputFile=/tmp/100%% done.pdf");
    }
}
