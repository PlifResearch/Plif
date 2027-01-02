use crate::contract::{BranchInfo, FileChange};
use crate::engine::Engine;
use crate::events::file_change;
use crate::messages;

impl Engine {
    pub(crate) async fn list_branches(&self, session: &str) -> Result<Vec<BranchInfo>, String> {
        let project = self.find(session)?.project;
        let branches = plif_core::agent_branches(&project, &self.home).await;
        Ok(branches
            .into_iter()
            .map(|branch| BranchInfo {
                name: branch.name,
                label: branch.label,
                worktree: branch.worktree,
            })
            .collect())
    }

    pub(crate) async fn branch_changes(
        &self,
        session: &str,
        branch: &str,
    ) -> Result<Vec<FileChange>, String> {
        let project = self.find(session)?.project;
        let changes = plif_core::branch_changes(&project, &self.home, branch)
            .await
            .map_err(|error| format!("{}: {error}", messages::BRANCH_UNREADABLE))?;
        Ok(changes
            .into_iter()
            .map(|change| file_change(change, &project))
            .collect())
    }
}
