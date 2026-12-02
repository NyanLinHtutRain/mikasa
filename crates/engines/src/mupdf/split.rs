use super::document::Document;
use crate::image::options::{field, select, shown_when};
use async_trait::async_trait;
use mikasa_core::catalog::Format;
use mikasa_core::detect::FileInfo;
use mikasa_core::errors::OpError;
use mikasa_core::jobs::JobContext;
use mikasa_core::operations::{
    Grouping, JobOutput, Operation, OperationDescriptor, OperationGroup, OptionKind, OptionValue,
    OptionValues, PageRange,
};
use mikasa_core::output::Naming;
use std::ops::RangeInclusive;
const MODE: &str = "splitBy";
const EACH: &str = "each";
const RANGES: &str = "ranges";
const EVERY: &str = "every";
const PAGE_RANGES: &str = "pageRanges";
const PAGES_PER_FILE: &str = "pagesPerFile";
/// Splits one PDF into numbered parts.
pub(super) struct Split {
    descriptor: OperationDescriptor,
}
impl Split {
    pub(super) fn new() -> Self {
        let modes = [
            (RANGES, "Page ranges"),
            (EVERY, "Every N pages"),
            (EACH, "One file per page"),
        ];
        let ranges = field(PAGE_RANGES, "Page ranges", OptionKind::PageRanges, None);
        let per_file = OptionKind::Number {
            min: Some(1.0),
            max: None,
            step: 1.0,
            unit: Some("pages".into()),
        };
        let per_file = field(
            PAGES_PER_FILE,
            "Pages per file",
            per_file,
            Some(OptionValue::Number(2.0)),
        );
        Self {
            descriptor: OperationDescriptor {
                id: "pdf.split".into(),
                group: OperationGroup::Tools,
                label: "Split".into(),
                icon: "Split".into(),
                description: String::new(),
                options: vec![
                    select(MODE, "Split by", &modes, EACH),
                    shown_when(ranges, MODE, RANGES),
                    shown_when(per_file, MODE, EVERY),
                ],
                editor: None,
                requires: Vec::new(),
                platforms: Vec::new(),
            }
            .described("Split a PDF into several files."),
        }
    }
}
#[async_trait]
impl Operation for Split {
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
        let (document, count) = Document::open(ctx, &input.path).await?;
        let parts = parts(options, count)?;
        let mut planned = Vec::with_capacity(parts.len());
        for (index, part) in parts.iter().enumerate() {
            let naming = Naming::Part {
                index: index as u32 + 1,
                format: Format::Pdf,
            };
            let output = ctx.planner().plan(&input.path, naming)?;
            let pages = format!("{}-{}", part.start(), part.end());
            let args = vec![
                input.path.clone().into(),
                output.path().into(),
                pages.into(),
            ];
            document.run("clean", args, None).await?;
            planned.push(output);
            ctx.progress((index + 1) as f32 / parts.len() as f32, None);
        }
        let files = planned
            .into_iter()
            .map(|output| ctx.planner().commit(output))
            .collect::<Result<_, _>>()?;
        Ok(JobOutput {
            files,
            ..JobOutput::default()
        })
    }
}
/// The page span of each part, dropping pages a document of `count` pages does not have.
fn parts(options: &OptionValues, count: u32) -> Result<Vec<RangeInclusive<u32>>, OpError> {
    let parts: Vec<RangeInclusive<u32>> = match options.text(MODE) {
        Some(RANGES) => options
            .text(PAGE_RANGES)
            .and_then(PageRange::parse_list)
            .unwrap_or_default()
            .into_iter()
            .map(|range| range.pages(count))
            .filter(|pages| !pages.is_empty())
            .collect(),
        Some(EVERY) => {
            let size = options.number(PAGES_PER_FILE).unwrap_or(1.0).max(1.0) as u32;
            (1..=count)
                .step_by(size as usize)
                .map(|start| start..=start.saturating_add(size - 1).min(count))
                .collect()
        }
        _ => (1..=count).map(|page| page..=page).collect(),
    };
    if parts.is_empty() {
        return Err(super::no_pages(count));
    }
    Ok(parts)
}
#[cfg(test)]
mod tests {
    use super::*;
    fn split_by(mode: &str, key: &str, value: OptionValue, count: u32) -> Vec<(u32, u32)> {
        let mut options = OptionValues::default();
        options.insert(MODE, OptionValue::Text(mode.into()));
        options.insert(key, value);
        let parts = parts(&options, count).unwrap();
        parts
            .iter()
            .map(|part| (*part.start(), *part.end()))
            .collect()
    }
    #[test]
    fn ranges_make_one_part_each_and_skip_missing_pages() {
        let ranges = OptionValue::Text("1-3, 4, 5-end, 9".into());
        let parts = split_by(RANGES, PAGE_RANGES, ranges, 6);
        assert_eq!(parts, [(1, 3), (4, 4), (5, 6)]);
    }
    #[test]
    fn every_n_pages_keeps_the_rest_in_the_last_part() {
        let parts = split_by(EVERY, PAGES_PER_FILE, OptionValue::Number(2.0), 5);
        assert_eq!(parts, [(1, 2), (3, 4), (5, 5)]);
    }
    #[test]
    fn each_page_is_its_own_part() {
        let parts = split_by(EACH, PAGE_RANGES, OptionValue::Text(String::new()), 3);
        assert_eq!(parts, [(1, 1), (2, 2), (3, 3)]);
    }
    #[test]
    fn ranges_outside_the_document_fail() {
        let mut options = OptionValues::default();
        options.insert(MODE, OptionValue::Text(RANGES.into()));
        options.insert(PAGE_RANGES, OptionValue::Text("8-9".into()));
        assert!(matches!(
            parts(&options, 3),
            Err(OpError::InvalidOptions(_))
        ));
    }
}
