use super::{generated, overlord};

pub(in crate::workspace) fn facts(panes: &[&overlord::Pane]) -> Vec<generated::Pane> {
    panes
        .iter()
        .map(|p| generated::Pane {
            idle: generated::is_idle(&p.state),
            approximate: p.state_approx,
            asked: p.pending_questions > 0,
        })
        .collect()
}
