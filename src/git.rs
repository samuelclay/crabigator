mod status;

pub(crate) use status::parse_remote_identity;
pub use status::{main_worktree, worktree_pr_scope, FileStatus, GitState};
#[cfg(test)]
pub use status::GitCommit;
