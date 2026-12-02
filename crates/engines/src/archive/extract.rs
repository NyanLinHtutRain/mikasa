//! Extract: the contents of a ZIP, TAR, TAR.GZ, GZ, RAR or 7Z go in a new folder named after it.
use std::ffi::OsString;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use mikasa_core::catalog::Format;
use mikasa_core::detect::FileInfo;
use mikasa_core::errors::OpError;
use mikasa_core::jobs::JobContext;
use mikasa_core::operations::{
    Grouping, JobOutput, Operation, OperationDescriptor, OperationGroup, OptionValues,
};
use tokio::sync::mpsc;

use super::failed;
use super::unpack::{self, Request, Shared};

const INPUTS: [Format; 6] = [
    Format::Zip,
    Format::Tar,
    Format::TarGz,
    Format::Gz,
    Format::Rar,
    Format::SevenZ,
];
const GROWTH: u64 = 20;
const CAP: u64 = 10 * 1024 * 1024 * 1024;

pub(super) struct Extract {
    descriptor: OperationDescriptor,
}

impl Extract {
    pub(super) fn new() -> Self {
        Self {
            descriptor: OperationDescriptor {
                id: "archive.extract".into(),
                group: OperationGroup::Convert,
                label: "Extract".into(),
                icon: "FolderOpen".into(),
                description: String::new(),
                options: Vec::new(),
                editor: None,
                requires: Vec::new(),
                platforms: Vec::new(),
            },
        }
    }
}

#[async_trait]
impl Operation for Extract {
    fn descriptor(&self) -> &OperationDescriptor {
        &self.descriptor
    }

    fn accepts(&self, files: &[FileInfo]) -> bool {
        !files.is_empty()
            && files
                .iter()
                .all(|file| file.format.is_some_and(|format| INPUTS.contains(&format)))
    }

    fn grouping(&self, _files: &[FileInfo], _options: &OptionValues) -> Grouping {
        Grouping::PerFile
    }

    async fn run(
        &self,
        ctx: &JobContext,
        inputs: &[FileInfo],
        _options: &OptionValues,
    ) -> Result<JobOutput, OpError> {
        let input = inputs.first().ok_or(OpError::Unsupported)?;
        let format = input.format.ok_or(OpError::Unsupported)?;
        let name = folder_name(&input.path, format);
        let planned = ctx.planner().plan_folder(&input.path, name.clone())?;
        let limit = input.size.saturating_mul(GROWTH).min(CAP);
        let (asks, mut questions) = mpsc::unbounded_channel();
        let shared = Arc::new(Shared::new(ctx.cancel_token().clone(), limit, asks));
        let mut request = Request {
            archive: input.path.clone(),
            folder: planned.path().to_path_buf(),
            password: None,
            single: (format == Format::Gz).then_some(name),
        };
        let total = input.size.max(1) as f32;
        loop {
            let (attempt, worker) = (request.clone(), shared.clone());
            let mut task = tokio::task::spawn_blocking(move || unpack::unpack(&attempt, &worker));
            let mut ticks = tokio::time::interval(Duration::from_millis(250));
            let result = loop {
                tokio::select! {
                    result = &mut task => break result.map_err(failed)?,
                    Some(answer) = questions.recv() => {
                        let _ = answer.send(ctx.ask_to_continue(growth_prompt(limit)).await);
                    }
                    _ = ticks.tick() => ctx.progress(shared.read() as f32 / total, None),
                }
            };
            match result {
                Ok(()) => break,
                Err(error @ (OpError::PasswordRequired | OpError::WrongPassword)) => {
                    let password = ctx.ask_password(error.message()).await;
                    request.password = Some(password.ok_or(OpError::Cancelled)?);
                    std::fs::remove_dir_all(&request.folder)?;
                    std::fs::create_dir(&request.folder)?;
                }
                Err(error) => return Err(error),
            }
        }
        Ok(JobOutput {
            files: vec![ctx.planner().commit_folder(planned)?],
            ..JobOutput::default()
        })
    }
}

/// `photos.zip` → `photos`, `backup.tar.gz` → `backup`, `notes.txt.gz` → `notes.txt`.
fn folder_name(path: &Path, format: Format) -> OsString {
    let stem = Path::new(path.file_stem().unwrap_or(path.as_os_str()));
    let tar = stem
        .extension()
        .is_some_and(|extension| extension.eq_ignore_ascii_case("tar"));
    match stem.file_stem() {
        Some(inner) if format == Format::TarGz && tar => inner.to_os_string(),
        _ => stem.as_os_str().to_os_string(),
    }
}

fn growth_prompt(limit: u64) -> String {
    if limit >= CAP {
        "The extracted files have passed 10 GB. Continue extracting?".into()
    } else {
        "The extracted files are already more than 20 times the size of the archive, which can mean an archive made to fill your disk. Continue extracting?".into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn folders_are_named_after_the_archive() {
        let cases = [
            ("photos.zip", Format::Zip, "photos"),
            ("backup.tar.gz", Format::TarGz, "backup"),
            ("Backup.TAR.GZ", Format::TarGz, "Backup"),
            ("site.tgz", Format::TarGz, "site"),
            ("notes.txt.gz", Format::Gz, "notes.txt"),
            ("my.photos.7z", Format::SevenZ, "my.photos"),
            ("download", Format::Rar, "download"),
        ];
        for (file, format, folder) in cases {
            assert_eq!(folder_name(Path::new(file), format), folder, "{file}");
        }
    }

    #[test]
    fn growth_is_capped_at_ten_gigabytes() {
        assert!(growth_prompt(CAP).contains("10 GB"));
        assert!(growth_prompt(1024).contains("20 times"));
    }
}
