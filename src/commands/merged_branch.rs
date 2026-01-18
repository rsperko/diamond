//! Shared utilities for detecting and handling merged branches.
//!
//! These functions check PR status from the forge (GitHub/GitLab) to detect
//! merged branches, which is especially important for squash-merged PRs that
//! git alone cannot detect as merged.

use crate::forge::{get_forge, PrState};
#[cfg(test)]
use crate::forge::Forge;
use crate::program_name::program_name;
use crate::ui;

/// Information about a PR associated with a branch
pub struct PrInfo {
    pub number: u64,
    pub state: PrState,
}

/// Check PR state for a branch using the default forge.
///
/// Returns `Some(PrInfo)` if a PR exists, `None` if:
/// - No forge configured
/// - Not authenticated
/// - No PR for this branch
/// - Any error occurred
///
/// This is a "best effort" check - callers should handle `None` gracefully.
pub fn get_pr_info(branch: &str) -> Option<PrInfo> {
    let forge = get_forge(None).ok()?;
    if forge.check_auth().is_err() {
        return None;
    }
    let pr = forge.pr_exists(branch).ok()??;
    Some(PrInfo {
        number: pr.number,
        state: pr.state,
    })
}

/// Check PR state using a provided forge (for testing).
#[cfg(test)]
fn get_pr_info_with_forge(branch: &str, forge: &dyn Forge) -> Option<PrInfo> {
    if forge.check_auth().is_err() {
        return None;
    }
    let pr = forge.pr_exists(branch).ok()??;
    Some(PrInfo {
        number: pr.number,
        state: pr.state,
    })
}

/// Check if a branch has a merged PR.
///
/// Returns `Some(pr_number)` if merged, `None` otherwise.
pub fn check_merged(branch: &str) -> Option<u64> {
    let info = get_pr_info(branch)?;
    if info.state == PrState::Merged {
        Some(info.number)
    } else {
        None
    }
}

/// Check if a branch has a merged PR using a provided forge (for testing).
#[cfg(test)]
pub fn check_merged_with_forge(branch: &str, forge: &dyn Forge) -> Option<u64> {
    let info = get_pr_info_with_forge(branch, forge)?;
    if info.state == PrState::Merged {
        Some(info.number)
    } else {
        None
    }
}

/// Warn if a branch has a merged PR (non-blocking, informational only).
///
/// Prints a warning and hint if the branch has a merged PR.
/// Does nothing if PR state can't be determined or PR is not merged.
pub fn warn_if_merged(branch: &str) {
    if let Some(pr_num) = check_merged(branch) {
        ui::warning(&format!(
            "Branch '{}' has a merged PR (#{})",
            branch, pr_num
        ));
        ui::hint(&format!("  Consider: {} delete {}", program_name(), branch));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::forge::mock::{MockForge, MockResponse};
    use crate::forge::{ForgeType, PrInfo as ForgePrInfo};
    use crate::test_context::{init_test_repo, TestRepoContext};
    use anyhow::Result;
    use std::collections::HashMap;
    use tempfile::tempdir;

    // ─────────────────────────────────────────────────────────────────────────
    // Test-only mock that supports setting PR state
    // ─────────────────────────────────────────────────────────────────────────

    struct StatefulMockForge {
        pr_states: HashMap<String, (u64, PrState)>,
    }

    impl StatefulMockForge {
        fn new() -> Self {
            Self {
                pr_states: HashMap::new(),
            }
        }

        fn set_pr(&mut self, branch: &str, number: u64, state: PrState) {
            self.pr_states.insert(branch.to_string(), (number, state));
        }
    }

    impl Forge for StatefulMockForge {
        fn forge_type(&self) -> ForgeType {
            ForgeType::GitHub
        }
        fn cli_name(&self) -> &str {
            "gh"
        }
        fn check_auth(&self) -> Result<()> {
            Ok(())
        }
        fn pr_exists(&self, branch: &str) -> Result<Option<ForgePrInfo>> {
            match self.pr_states.get(branch) {
                Some((number, state)) => Ok(Some(ForgePrInfo {
                    number: *number,
                    url: format!("https://github.com/test/repo/pull/{}", number),
                    title: "Test PR".to_string(),
                    state: *state,
                    head_ref: branch.to_string(),
                    base_ref: "main".to_string(),
                })),
                None => Ok(None),
            }
        }
        fn create_pr(&self, _: &str, _: &str, _: &str, _: &str, _: &crate::forge::PrOptions) -> Result<String> {
            unimplemented!()
        }
        fn get_pr_info(&self, _: &str) -> Result<ForgePrInfo> {
            unimplemented!()
        }
        fn get_pr_chain(&self, _: &str) -> Result<Vec<ForgePrInfo>> {
            unimplemented!()
        }
        fn is_branch_merged(&self, _: &str, _: &str) -> Result<bool> {
            unimplemented!()
        }
        fn get_pr_full_info(&self, _: &str) -> Result<crate::forge::PrFullInfo> {
            unimplemented!()
        }
        fn get_pr_body(&self, _: &str) -> Result<String> {
            unimplemented!()
        }
        fn update_pr_base(&self, _: &str, _: &str) -> Result<()> {
            unimplemented!()
        }
        fn update_pr_body(&self, _: &str, _: &str) -> Result<()> {
            unimplemented!()
        }
        fn mark_pr_ready(&self, _: &str) -> Result<()> {
            unimplemented!()
        }
        fn enable_auto_merge(&self, _: &str, _: &str) -> Result<()> {
            unimplemented!()
        }
        fn merge_pr(&self, _: &str, _: crate::forge::MergeMethod, _: bool) -> Result<()> {
            unimplemented!()
        }
        fn open_pr_in_browser(&self, _: &str) -> Result<()> {
            unimplemented!()
        }
    }

    // ─────────────────────────────────────────────────────────────────────────
    // Tests with StatefulMockForge (test actual logic with different PR states)
    // ─────────────────────────────────────────────────────────────────────────

    #[test]
    fn test_get_pr_info_returns_merged_state() {
        let mut mock = StatefulMockForge::new();
        mock.set_pr("feature", 42, PrState::Merged);

        let result = get_pr_info_with_forge("feature", &mock);
        assert!(result.is_some());
        let info = result.unwrap();
        assert_eq!(info.number, 42);
        assert_eq!(info.state, PrState::Merged);
    }

    #[test]
    fn test_get_pr_info_returns_closed_state() {
        let mut mock = StatefulMockForge::new();
        mock.set_pr("abandoned", 99, PrState::Closed);

        let result = get_pr_info_with_forge("abandoned", &mock);
        assert!(result.is_some());
        let info = result.unwrap();
        assert_eq!(info.number, 99);
        assert_eq!(info.state, PrState::Closed);
    }

    #[test]
    fn test_get_pr_info_returns_open_state() {
        let mut mock = StatefulMockForge::new();
        mock.set_pr("wip", 123, PrState::Open);

        let result = get_pr_info_with_forge("wip", &mock);
        assert!(result.is_some());
        let info = result.unwrap();
        assert_eq!(info.number, 123);
        assert_eq!(info.state, PrState::Open);
    }

    #[test]
    fn test_get_pr_info_returns_none_for_no_pr() {
        let mock = StatefulMockForge::new();

        let result = get_pr_info_with_forge("no-pr-branch", &mock);
        assert!(result.is_none());
    }

    #[test]
    fn test_check_merged_returns_pr_number_when_merged() {
        let mut mock = StatefulMockForge::new();
        mock.set_pr("merged-branch", 42, PrState::Merged);

        let result = check_merged_with_forge("merged-branch", &mock);
        assert_eq!(result, Some(42));
    }

    #[test]
    fn test_check_merged_returns_none_for_open_pr() {
        let mut mock = StatefulMockForge::new();
        mock.set_pr("open-branch", 42, PrState::Open);

        let result = check_merged_with_forge("open-branch", &mock);
        assert!(result.is_none(), "Open PR should not be considered merged");
    }

    #[test]
    fn test_check_merged_returns_none_for_closed_pr() {
        let mut mock = StatefulMockForge::new();
        mock.set_pr("closed-branch", 42, PrState::Closed);

        let result = check_merged_with_forge("closed-branch", &mock);
        assert!(result.is_none(), "Closed (not merged) PR should not be considered merged");
    }

    #[test]
    fn test_check_merged_returns_none_when_no_pr() {
        let mock = StatefulMockForge::new();

        let result = check_merged_with_forge("no-pr", &mock);
        assert!(result.is_none());
    }

    // ─────────────────────────────────────────────────────────────────────────
    // Tests with MockForge (error handling)
    // ─────────────────────────────────────────────────────────────────────────

    #[test]
    fn test_get_pr_info_handles_auth_failure() {
        let mock = MockForge::new(ForgeType::GitHub);
        mock.set_response("check_auth", MockResponse::Error("not authenticated".to_string()));

        let result = get_pr_info_with_forge("feature", &mock);
        assert!(result.is_none(), "Should return None when auth fails");
    }

    #[test]
    fn test_get_pr_info_handles_api_error() {
        let mock = MockForge::new(ForgeType::GitHub);
        mock.set_response("pr_exists:feature", MockResponse::Error("API error".to_string()));

        let result = get_pr_info_with_forge("feature", &mock);
        assert!(result.is_none(), "Should return None on API error");
    }

    // ─────────────────────────────────────────────────────────────────────────
    // Tests without forge (graceful degradation)
    // ─────────────────────────────────────────────────────────────────────────

    #[test]
    fn test_get_pr_info_returns_none_without_forge() {
        let dir = tempdir().unwrap();
        let _repo = init_test_repo(dir.path()).unwrap();
        let _ctx = TestRepoContext::new(dir.path());

        // In test environment, no forge is configured (no remote)
        // This should return None without panicking
        let result = get_pr_info("any-branch");
        assert!(result.is_none());
    }

    #[test]
    fn test_check_merged_returns_none_without_forge() {
        let dir = tempdir().unwrap();
        let _repo = init_test_repo(dir.path()).unwrap();
        let _ctx = TestRepoContext::new(dir.path());

        let result = check_merged("any-branch");
        assert!(result.is_none());
    }

    #[test]
    fn test_warn_if_merged_does_not_panic_without_forge() {
        let dir = tempdir().unwrap();
        let _repo = init_test_repo(dir.path()).unwrap();
        let _ctx = TestRepoContext::new(dir.path());

        // Should complete without panicking even with no forge
        warn_if_merged("any-branch");
    }
}
