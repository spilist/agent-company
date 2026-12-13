/// Default interactive shortcuts on a working agent with a reviewed draft.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Shortcut {
    Enter,
    Tab,
    #[serde(rename = "C-x C-s")]
    CtrlXCtrlS,
}

impl Shortcut {
    pub fn bytes(self) -> &'static str {
        match self {
            Self::Enter => "\r",
            Self::Tab => "\t",
            Self::CtrlXCtrlS => "\x18\x13",
        }
    }
}

/// Missing actions have no qualified shortcut. Never substitute another intent.
#[derive(Clone, Copy, serde::Serialize)]
pub struct Shortcuts {
    pub queue: Option<Shortcut>,
    pub steer: Option<Shortcut>,
}

pub fn shortcuts(agent: &str) -> Shortcuts {
    use Shortcut::{CtrlXCtrlS, Enter, Tab};
    let (queue, steer) = match agent {
        "codex" => (Some(Tab), Some(Enter)),
        "claude" => (Some(Enter), Some(CtrlXCtrlS)),
        _ => (None, None),
    };
    Shortcuts { queue, steer }
}

impl Shortcuts {
    pub fn action(self, intent: &str) -> Option<Shortcut> {
        match intent {
            "queue" => self.queue,
            "steer" => self.steer,
            _ => None,
        }
    }
}
