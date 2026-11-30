use tokio_util::sync::CancellationToken;

use crate::output::OutputPlanner;

pub struct JobContext {
    cancel: CancellationToken,
    planner: OutputPlanner,
}

impl JobContext {
    pub fn new(cancel: CancellationToken, planner: OutputPlanner) -> Self {
        Self { cancel, planner }
    }

    pub fn cancel_token(&self) -> &CancellationToken {
        &self.cancel
    }

    pub fn is_cancelled(&self) -> bool {
        self.cancel.is_cancelled()
    }

    pub fn planner(&self) -> &OutputPlanner {
        &self.planner
    }

    #[cfg(test)]
    pub fn for_test(output_folder: &std::path::Path) -> Self {
        use crate::output::OutputLocation;
        Self::new(
            CancellationToken::new(),
            OutputPlanner::new(OutputLocation::Folder(output_folder.to_path_buf())),
        )
    }
}
