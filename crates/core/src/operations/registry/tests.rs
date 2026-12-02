use std::path::PathBuf;
use std::sync::Arc;

use async_trait::async_trait;

use crate::catalog::{Family, Format};
use crate::detect::FileInfo;
use crate::errors::OpError;
use crate::jobs::JobContext;
use crate::operations::{
    EngineAvailability, EngineId, Grouping, JobOutput, Operation, OperationDescriptor,
    OperationGroup, OptionValues, Platform, Registry,
};

struct Fake {
    descriptor: OperationDescriptor,
    family: Family,
}

#[async_trait]
impl Operation for Fake {
    fn descriptor(&self) -> &OperationDescriptor {
        &self.descriptor
    }

    fn accepts(&self, files: &[FileInfo]) -> bool {
        files.iter().all(|f| f.family == Some(self.family))
    }

    fn grouping(&self, _files: &[FileInfo], _options: &OptionValues) -> Grouping {
        Grouping::PerFile
    }

    async fn run(
        &self,
        _ctx: &JobContext,
        _inputs: &[FileInfo],
        _options: &OptionValues,
    ) -> Result<JobOutput, OpError> {
        Ok(JobOutput::default())
    }
}

fn fake(id: &str, family: Family, requires: &[EngineId], platforms: &[Platform]) -> Arc<Fake> {
    Arc::new(Fake {
        descriptor: OperationDescriptor {
            id: id.into(),
            group: OperationGroup::Tools,
            label: id.into(),
            icon: "Wrench".into(),
            description: String::new(),
            options: Vec::new(),
            editor: None,
            requires: requires.to_vec(),
            platforms: platforms.to_vec(),
        },
        family,
    })
}

fn file(format: Format) -> FileInfo {
    FileInfo {
        path: PathBuf::from("x"),
        name: "x".into(),
        size: 1,
        format: Some(format),
        family: Some(format.family()),
        is_dir: false,
        reason: None,
    }
}

fn ids(registry: &Registry, files: &[FileInfo], engines: &EngineAvailability) -> Vec<String> {
    registry
        .for_files(files, Platform::current(), engines)
        .into_iter()
        .map(|listed| listed.descriptor.id)
        .collect()
}

fn other_platform() -> Platform {
    match Platform::current() {
        Platform::Macos => Platform::Linux,
        _ => Platform::Macos,
    }
}

#[test]
fn get_finds_registered_operations() {
    let mut registry = Registry::default();
    registry.register(fake("image.resize", Family::Image, &[], &[]));
    assert!(registry.get("image.resize").is_some());
    assert!(registry.get("image.rotate").is_none());
}

#[test]
fn lists_only_operations_that_accept_every_file() {
    let mut registry = Registry::default();
    registry.register(fake("image.resize", Family::Image, &[], &[]));
    registry.register(fake("pdf.merge", Family::Pdf, &[], &[]));
    let engines = EngineAvailability::default();

    let images = [file(Format::Png), file(Format::Jpg)];
    assert_eq!(ids(&registry, &images, &engines), ["image.resize"]);
    let mixed = [file(Format::Png), file(Format::Pdf)];
    assert!(ids(&registry, &mixed, &engines).is_empty());
}

#[test]
fn keeps_registration_order() {
    let mut registry = Registry::default();
    for id in ["b", "a", "c"] {
        registry.register(fake(id, Family::Image, &[], &[]));
    }
    let files = [file(Format::Png)];
    assert_eq!(
        ids(&registry, &files, &EngineAvailability::default()),
        ["b", "a", "c"]
    );
}

#[test]
fn hides_operations_for_other_platforms() {
    let mut registry = Registry::default();
    registry.register(fake("here", Family::Image, &[], &[Platform::current()]));
    registry.register(fake("elsewhere", Family::Image, &[], &[other_platform()]));
    let files = [file(Format::Png)];
    assert_eq!(
        ids(&registry, &files, &EngineAvailability::default()),
        ["here"]
    );
}

#[test]
fn hides_operations_missing_a_bundled_engine() {
    let mut registry = Registry::default();
    registry.register(fake("video.trim", Family::Video, &[EngineId::Ffmpeg], &[]));
    let files = [file(Format::Mp4)];

    assert!(ids(&registry, &files, &EngineAvailability::default()).is_empty());
    let mut engines = EngineAvailability::default();
    engines.set(EngineId::Ffmpeg, true);
    assert_eq!(ids(&registry, &files, &engines), ["video.trim"]);
}

#[test]
fn lists_operations_missing_libreoffice_with_a_note() {
    let mut registry = Registry::default();
    let requires = [EngineId::Pandoc, EngineId::LibreOffice];
    registry.register(fake("convert.pdf", Family::Document, &requires, &[]));
    let mut engines = EngineAvailability::default();
    engines.set(EngineId::Pandoc, true);
    engines.set(EngineId::LibreOffice, false);

    let listed = registry.for_files(&[file(Format::Docx)], Platform::current(), &engines);
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].missing_engines, [EngineId::LibreOffice]);

    engines.set(EngineId::LibreOffice, true);
    let listed = registry.for_files(&[file(Format::Docx)], Platform::current(), &engines);
    assert!(listed[0].missing_engines.is_empty());
}
#[test]
fn hides_operations_missing_pages() {
    let mut registry = Registry::default();
    let requires = [EngineId::Pandoc, EngineId::Pages];
    registry.register(fake("convert.pages", Family::Document, &requires, &[]));
    let files = [file(Format::Docx)];
    let mut engines = EngineAvailability::default();
    engines.set(EngineId::Pandoc, true);
    assert!(ids(&registry, &files, &engines).is_empty());
    engines.set(EngineId::Pages, true);
    assert_eq!(ids(&registry, &files, &engines), ["convert.pages"]);
}
