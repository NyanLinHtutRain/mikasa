use super::pdfwrite::Source;
use crate::compress::{self, Goal, Preset, size_label};
use async_trait::async_trait;
use mikasa_core::catalog::Format;
use mikasa_core::detect::FileInfo;
use mikasa_core::errors::OpError;
use mikasa_core::jobs::JobContext;
use mikasa_core::operations::{
    Grouping, JobOutput, Operation, OperationDescriptor, OperationGroup, OptionValues,
};
use mikasa_core::output::Naming;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use tempfile::TempDir;

/// Image resolutions the target size search tries, from sharpest to smallest.
const TARGET_DPI: [u32; 7] = [300, 200, 150, 100, 72, 50, 36];
/// Most runs a target size search makes, for progress.
const TARGET_RUNS: f32 = 4.0;

/// Downsamples and recompresses the images in PDFs; text and vector art stay sharp.
pub(super) struct Compress {
    descriptor: OperationDescriptor,
}

impl Compress {
    pub(super) fn new() -> Self {
        Self {
            descriptor: OperationDescriptor {
                id: "pdf.compress".into(),
                group: OperationGroup::Tools,
                label: "Compress".into(),
                icon: "Shrink".into(),
                options: compress::fields(),
                editor: None,
                requires: Vec::new(),
                platforms: Vec::new(),
            },
        }
    }
}

#[async_trait]
impl Operation for Compress {
    fn descriptor(&self) -> &OperationDescriptor {
        &self.descriptor
    }

    fn accepts(&self, files: &[FileInfo]) -> bool {
        !files.is_empty() && files.iter().all(|file| file.format == Some(Format::Pdf))
    }

    fn grouping(&self, _files: &[FileInfo], _options: &OptionValues) -> Grouping {
        Grouping::PerFile
    }

    async fn run(
        &self,
        ctx: &JobContext,
        inputs: &[FileInfo],
        options: &OptionValues,
    ) -> Result<JobOutput, OpError> {
        let [input] = inputs else {
            return Err(OpError::Unsupported);
        };
        let naming = Naming::Suffixed {
            suffix: "compressed",
            format: Format::Pdf,
        };
        let planned = ctx.planner().plan(&input.path, naming)?;
        let mut source = Source::new(ctx, &input.path);
        let note = match compress::goal(options) {
            Goal::Preset(preset) => {
                source
                    .write(&preset_args(preset), planned.path(), 0.0..1.0)
                    .await?;
                let size = tokio::fs::metadata(planned.path()).await?.len();
                (size >= input.size).then(|| {
                    format!(
                        "{} did not get smaller with this preset. Try Small or a target size.",
                        input.name
                    )
                })
            }
            Goal::Target(target) => {
                let size = search(&mut source, target, planned.path()).await?;
                (size > target).then(|| {
                    format!(
                        "The smallest {} could get is {}, above the {} target. Try a larger target.",
                        input.name,
                        size_label(size),
                        size_label(target)
                    )
                })
            }
        };
        Ok(JobOutput {
            files: vec![ctx.planner().commit(planned)?],
            text: note,
            ..JobOutput::default()
        })
    }
}

fn preset_args(preset: Preset) -> Vec<OsString> {
    let settings = match preset {
        Preset::Small => "/screen",
        Preset::Balanced => "/ebook",
        Preset::High => "/printer",
    };
    vec![format!("-dPDFSETTINGS={settings}").into()]
}

fn target_args(dpi: u32) -> Vec<OsString> {
    let args = [
        "-dPDFSETTINGS=/ebook".to_string(),
        format!("-dColorImageResolution={dpi}"),
        format!("-dGrayImageResolution={dpi}"),
    ];
    args.map(OsString::from).to_vec()
}

/// Finds the sharpest attempt in [`TARGET_DPI`] that fits in `target` bytes, or else the smallest,
/// copies it to `output` and returns its size.
async fn search(source: &mut Source<'_>, target: u64, output: &Path) -> Result<u64, OpError> {
    let mut attempts = Attempts {
        source,
        folder: tempfile::tempdir()?,
        sizes: [None; TARGET_DPI.len()],
        runs: 0.0,
    };
    let (mut low, mut high) = (0, TARGET_DPI.len());
    while low < high {
        let middle = (low + high) / 2;
        if attempts.size(middle).await? <= target {
            high = middle;
        } else {
            low = middle + 1;
        }
    }
    let index = low.min(TARGET_DPI.len() - 1);
    let size = attempts.size(index).await?;
    tokio::fs::copy(attempts.path(index), output).await?;
    Ok(size)
}

/// The target size search's runs, each written once to its own file.
struct Attempts<'a, 'b> {
    source: &'a mut Source<'b>,
    folder: TempDir,
    sizes: [Option<u64>; TARGET_DPI.len()],
    runs: f32,
}

impl Attempts<'_, '_> {
    async fn size(&mut self, index: usize) -> Result<u64, OpError> {
        if let Some(size) = self.sizes[index] {
            return Ok(size);
        }
        let start = (self.runs / TARGET_RUNS).min(0.99);
        let end = ((self.runs + 1.0) / TARGET_RUNS).min(1.0);
        self.runs += 1.0;
        let path = self.path(index);
        let args = target_args(TARGET_DPI[index]);
        self.source.write(&args, &path, start..end).await?;
        let size = tokio::fs::metadata(&path).await?.len();
        self.sizes[index] = Some(size);
        Ok(size)
    }

    fn path(&self, index: usize) -> PathBuf {
        self.folder
            .path()
            .join(format!("{}dpi.pdf", TARGET_DPI[index]))
    }
}
