use std::sync::Arc;

use serde::{Deserialize, Serialize};
use specta::Type;

use crate::detect::FileInfo;

use super::Operation;
use super::descriptor::{OperationDescriptor, Platform};
use super::engines::{EngineAvailability, EngineId};

/// An operation the grid shows, with the user-installed engines it still needs.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct ListedOperation {
    pub descriptor: OperationDescriptor,
    pub missing_engines: Vec<EngineId>,
}

/// All operations, in display order.
#[derive(Default)]
pub struct Registry {
    operations: Vec<Arc<dyn Operation>>,
}

impl Registry {
    pub fn register(&mut self, operation: Arc<dyn Operation>) {
        self.operations.push(operation);
    }

    pub fn get(&self, id: &str) -> Option<Arc<dyn Operation>> {
        self.operations
            .iter()
            .find(|op| op.descriptor().id == id)
            .cloned()
    }

    pub fn descriptors(&self) -> impl Iterator<Item = &OperationDescriptor> {
        self.operations.iter().map(|op| op.descriptor())
    }
    pub fn for_files(
        &self,
        files: &[FileInfo],
        platform: Platform,
        engines: &EngineAvailability,
    ) -> Vec<ListedOperation> {
        self.operations
            .iter()
            .filter_map(|op| {
                let descriptor = op.descriptor();
                let runs_here =
                    descriptor.platforms.is_empty() || descriptor.platforms.contains(&platform);
                if !runs_here || !op.accepts(files) {
                    return None;
                }
                let listed = op.descriptor_for(files);
                let missing_engines: Vec<EngineId> = listed
                    .requires
                    .iter()
                    .copied()
                    .filter(|engine| !engines.is_available(*engine))
                    .collect();
                if missing_engines
                    .iter()
                    .any(|engine| engine.hidden_when_missing())
                {
                    return None;
                }
                Some(ListedOperation {
                    descriptor: listed,
                    missing_engines,
                })
            })
            .collect()
    }
}

#[cfg(test)]
mod tests;
