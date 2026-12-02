use super::document::Document;
use super::redact;
use crate::image::options::field;
use async_trait::async_trait;
use mikasa_core::catalog::Format;
use mikasa_core::detect::FileInfo;
use mikasa_core::errors::OpError;
use mikasa_core::jobs::JobContext;
use mikasa_core::operations::{
    Grouping, JobOutput, Operation, OperationDescriptor, OperationGroup, OptionField, OptionKind,
    OptionValue, OptionValues, VisibleIf,
};
use mikasa_core::output::Naming;
use std::ffi::OsString;

const PASSWORD: &str = "password";
const RESTRICT: &str = "restrict";
const OWNER_PASSWORD: &str = "ownerPassword";
const ALLOW_PRINTING: &str = "allowPrinting";
const ALLOW_COPYING: &str = "allowCopying";
const ALL_PERMISSIONS: i32 = -4;
const PRINT_PERMISSIONS: i32 = 4 | 2048;
const COPY_PERMISSION: i32 = 16;

/// Encrypts PDFs with AES-256 behind an open password and an optional owner password.
pub(super) struct Protect {
    descriptor: OperationDescriptor,
}

impl Protect {
    pub(super) fn new() -> Self {
        let restrict = field(
            RESTRICT,
            "Restrict printing and copying",
            OptionKind::Toggle,
            Some(OptionValue::Bool(false)),
        );
        let allow = |key, label| {
            let field = field(
                key,
                label,
                OptionKind::Toggle,
                Some(OptionValue::Bool(true)),
            );
            when_restricted(field)
        };
        let owner = field(OWNER_PASSWORD, "Owner password", OptionKind::Password, None);
        Self {
            descriptor: tool(
                "pdf.protect",
                "Add password",
                "Lock",
                vec![
                    field(PASSWORD, "Open password", OptionKind::Password, None),
                    restrict,
                    when_restricted(owner),
                    allow(ALLOW_PRINTING, "Allow printing"),
                    allow(ALLOW_COPYING, "Allow copying"),
                ],
            )
            .described("Lock a PDF so it needs a password to open."),
        }
    }
}

#[async_trait]
impl Operation for Protect {
    fn descriptor(&self) -> &OperationDescriptor {
        &self.descriptor
    }

    fn accepts(&self, files: &[FileInfo]) -> bool {
        all_pdfs(files)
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
        let lock = Lock::from_options(options)?;
        let (document, _) = Document::open(ctx, &input.path).await?;
        write(ctx, &document, "protected", lock.args(), &lock.secrets()).await
    }
}

/// Writes a copy of a PDF without encryption, opened with the current password.
pub(super) struct Unprotect {
    descriptor: OperationDescriptor,
}

impl Unprotect {
    pub(super) fn new() -> Self {
        let password = field(
            PASSWORD,
            "Current password",
            OptionKind::Password,
            Some(OptionValue::Text(String::new())),
        );
        Self {
            descriptor: tool(
                "pdf.unprotect",
                "Remove password",
                "LockOpen",
                vec![password],
            )
            .described("Save a copy of a PDF that opens without a password."),
        }
    }
}

#[async_trait]
impl Operation for Unprotect {
    fn descriptor(&self) -> &OperationDescriptor {
        &self.descriptor
    }

    fn accepts(&self, files: &[FileInfo]) -> bool {
        all_pdfs(files)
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
        let password = options
            .text(PASSWORD)
            .filter(|password| !password.is_empty());
        let password = password.map(String::from);
        let (document, _) = Document::open_with(ctx, &input.path, password).await?;
        write(ctx, &document, "unprotected", vec!["-D".into()], &[]).await
    }
}

/// The new encryption for a protected PDF.
#[derive(Debug, PartialEq)]
struct Lock {
    open: String,
    /// The owner password and the permission flags it guards.
    owner: Option<(String, i32)>,
}

impl Lock {
    fn from_options(options: &OptionValues) -> Result<Self, OpError> {
        let open = options.text(PASSWORD).unwrap_or_default();
        if open.is_empty() {
            return Err(invalid("Enter a password to open the PDF."));
        }
        if options.flag(RESTRICT) != Some(true) {
            return Ok(Self {
                open: open.into(),
                owner: None,
            });
        }
        let owner = options.text(OWNER_PASSWORD).unwrap_or_default();
        if owner.is_empty() {
            return Err(invalid(
                "Enter an owner password to restrict printing and copying.",
            ));
        }
        if owner == open {
            return Err(invalid(
                "Choose an owner password that differs from the open password.",
            ));
        }
        let mut permissions = ALL_PERMISSIONS;
        if options.flag(ALLOW_PRINTING) == Some(false) {
            permissions &= !PRINT_PERMISSIONS;
        }
        if options.flag(ALLOW_COPYING) == Some(false) {
            permissions &= !COPY_PERMISSION;
        }
        Ok(Self {
            open: open.into(),
            owner: Some((owner.into(), permissions)),
        })
    }

    fn args(&self) -> Vec<OsString> {
        let mut args: Vec<OsString> = vec!["-E".into(), "aes-256".into()];
        args.extend(["-U".into(), self.open.clone().into()]);
        if let Some((owner, permissions)) = &self.owner {
            args.extend(["-O".into(), owner.into()]);
            args.extend(["-P".into(), permissions.to_string().into()]);
        }
        args
    }

    fn secrets(&self) -> Vec<&str> {
        let owner = self.owner.as_ref().map(|(owner, _)| owner.as_str());
        [Some(self.open.as_str()), owner]
            .into_iter()
            .flatten()
            .collect()
    }
}

/// Runs `mutool clean <flags>` on `document` into a new `<name>-<suffix>.pdf`.
async fn write(
    ctx: &JobContext,
    document: &Document<'_>,
    suffix: &'static str,
    mut args: Vec<OsString>,
    secrets: &[&str],
) -> Result<JobOutput, OpError> {
    let naming = Naming::Suffixed {
        suffix,
        format: Format::Pdf,
    };
    let planned = ctx.planner().plan(document.path(), naming)?;
    args.extend([document.path().into(), planned.path().into()]);
    document
        .run("clean", args, None)
        .await
        .map_err(|error| redact(error, secrets))?;
    Ok(JobOutput {
        files: vec![ctx.planner().commit(planned)?],
        ..JobOutput::default()
    })
}

fn tool(id: &str, label: &str, icon: &str, options: Vec<OptionField>) -> OperationDescriptor {
    OperationDescriptor {
        id: id.into(),
        group: OperationGroup::Tools,
        label: label.into(),
        icon: icon.into(),
        description: String::new(),
        options,
        editor: None,
        requires: Vec::new(),
        platforms: Vec::new(),
    }
}

fn when_restricted(mut field: OptionField) -> OptionField {
    field.visible_if = Some(VisibleIf {
        key: RESTRICT.into(),
        equals: OptionValue::Bool(true),
    });
    field
}

fn all_pdfs(files: &[FileInfo]) -> bool {
    !files.is_empty() && files.iter().all(|file| file.format == Some(Format::Pdf))
}

fn invalid(message: &str) -> OpError {
    OpError::InvalidOptions(message.into())
}

#[cfg(test)]
mod tests;
