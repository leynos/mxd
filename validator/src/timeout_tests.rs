//! Check timeout restoration independently of scheduling and through a PTY.

use std::{process::Command, time::Duration};

use rstest::rstest;

use super::*;

fn set_timeout(state: &mut Option<Duration>, value: Option<Duration>) { *state = value; }

#[rstest]
#[case::success(false)]
#[case::early_error(true)]
fn subsequent_operation_sees_baseline(#[case] fail: bool) {
    let mut state = Some(DEFAULT_EXPECT_TIMEOUT);
    let temporary = Duration::from_millis(17);
    let result = with_expect_timeout(&mut state, temporary, set_timeout, |active| {
        assert_eq!(*active, Some(temporary), "temporary setting must be active");
        if fail {
            return Err("early");
        }
        Ok(())
    });
    assert_eq!(result.is_err(), fail, "preserve the operation result");
    assert_eq!(
        state,
        Some(DEFAULT_EXPECT_TIMEOUT),
        "restore the next operation's budget"
    );
}

#[cfg(panic = "unwind")]
#[test]
fn unwind_restores_baseline() {
    let mut state = Some(DEFAULT_EXPECT_TIMEOUT);
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        with_expect_timeout(&mut state, Duration::ZERO, set_timeout, |_| {
            panic!("unwind")
        });
    }));
    assert!(result.is_err(), "the panic must propagate past the guard");
    assert_eq!(state, Some(DEFAULT_EXPECT_TIMEOUT), "restore on unwind");
}

#[test]
fn real_session_keeps_matching_after_negative_checks() -> Result<(), AnyError> {
    let mut command = Command::new("sh");
    command.args([
        "-c",
        "printf ready; read -r line; printf markerunexpected; read -r line; printf done",
    ]);
    let mut session = scopeguard::guard(Session::spawn(command)?, |mut session| {
        drop(terminate_hx(&mut session));
    });
    expect_output_with_timeout(&mut session, "ready", "start", Duration::from_secs(5))?;
    expect_no_match(&mut session, "unexpected", "too soon")?;
    session.send_line("go")?;
    expect_output(&mut session, "marker", "before negative check")?;
    let error = expect_no_match(&mut session, "unexpected", "unexpected match")
        .expect_err("the synchronized response must be detected");
    if error.to_string() != "unexpected match" {
        return Err(AnyError::msg(format!(
            "lost unexpected match context: {error}"
        )));
    }
    session.send_line("finish")?;
    expect_output(&mut session, "done", "finish")?;
    let eof = expect_output(&mut session, "absent", "after exit")
        .expect_err("an exited session cannot match another prompt");
    if !eof.to_string().contains("after exit") {
        return Err(AnyError::msg(format!("lost EOF context: {eof}")));
    }
    Ok(())
}
