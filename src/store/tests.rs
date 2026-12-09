use std::io;

use crate::scoop::process::ScoopOp;

use super::actions::resolve_hold_flag_outcome;
use super::state::TaskbarProgress;
use super::tasks::compute_taskbar_progress;

#[test]
fn taskbar_progress_covers_idle_indeterminate_normal_and_error_states() {
    assert_eq!(
        compute_taskbar_progress(false, 0, 0, 0, false, false),
        TaskbarProgress::None
    );
    assert_eq!(
        compute_taskbar_progress(false, 0, 0, 0, true, false),
        TaskbarProgress::Indeterminate
    );
    assert_eq!(
        compute_taskbar_progress(true, 1, 1, 0, false, false),
        TaskbarProgress::Indeterminate
    );
    assert_eq!(
        compute_taskbar_progress(true, 2, 4, 2, false, false),
        TaskbarProgress::Normal(0.5)
    );
    assert_eq!(
        compute_taskbar_progress(false, 0, 0, 0, false, true),
        TaskbarProgress::Error
    );
    // Active task takes precedence over stale error flash.
    assert_eq!(
        compute_taskbar_progress(true, 1, 2, 1, false, true),
        TaskbarProgress::Normal(0.5)
    );
}

#[test]
fn resolve_hold_flag_outcome_handles_success_and_error_paths() {
    assert_eq!(
        resolve_hold_flag_outcome("neovim", true, Ok(Ok(true))),
        Ok(ScoopOp::Hold("neovim".to_owned()))
    );
    assert_eq!(
        resolve_hold_flag_outcome("neovim", false, Ok(Ok(false))),
        Ok(ScoopOp::Unhold("neovim".to_owned()))
    );

    let io_err = resolve_hold_flag_outcome(
        "neovim",
        true,
        Ok(Err(io::Error::new(io::ErrorKind::PermissionDenied, "denied"))),
    )
    .expect_err("io error must surface");
    assert!(io_err.contains("denied"));

    let join_err = resolve_hold_flag_outcome("neovim", false, Err("worker panicked".to_owned()))
        .expect_err("blocking task error must surface");
    assert!(join_err.contains("worker panicked"));
}
