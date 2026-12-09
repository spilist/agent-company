// Generated from journal/spec/Worker.lean.
/// A session's work is over once its sortie was reported or set waiting, or its turn ended with
/// nothing taken.
#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing)]
pub fn over(taken: bool, reported: bool, rested: bool) -> bool {
    reported || (rested && !taken)
}

/// What a pass knows of one worker session. `gone`: overlord lists no pane with the recorded id
/// whose process is the recorded shell or the agent that `enter` started; `matching`: that pane's
/// directory is the recorded one too; `marked`: the exit mark exists; `registered`: its grant is
/// recorded; `certain`: the pane shows an agent with a certain session id; `exited`: the exit status
/// is written; `resting`: the agent waits for input; `dirty`: the slot holds uncommitted work.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Facts {
    pub gone: bool,
    pub matching: bool,
    pub marked: bool,
    pub registered: bool,
    pub certain: bool,
    pub exited: bool,
    pub over: bool,
    pub resting: bool,
    pub dirty: bool,
}

/// What one pass does for a session; `exit` writes the exit mark and then types the exit text.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Act {
    Wait,
    Register,
    Exit,
    Close,
    Release,
    Keep,
}

#[rustfmt::skip]
#[allow(unused_parens, unused_variables, clippy::needless_borrow, clippy::deref_addrof, clippy::match_like_matches_macro, clippy::unnecessary_to_owned, clippy::redundant_slicing)]
pub fn act(f: &Facts) -> Act {
    if f.gone {
        if f.marked && !f.dirty {
            Act::Release
        } else {
            Act::Keep
        }
    } else if !f.matching {
        Act::Keep
    } else if f.marked {
        Act::Close
    } else if !f.registered {
        if f.exited {
            Act::Keep
        } else if f.certain {
            Act::Register
        } else {
            Act::Wait
        }
    } else if !f.over {
        if f.exited {
            Act::Keep
        } else {
            Act::Wait
        }
    } else if f.exited || f.resting {
        Act::Exit
    } else {
        Act::Wait
    }
}

#[cfg(test)]
#[rustfmt::skip]
impl crate::test_lean::Case for Facts {
    fn read(value: &serde_json::Value) -> Self {
        Self { gone: crate::test_lean::Case::read(&value[0]), matching: crate::test_lean::Case::read(&value[1]), marked: crate::test_lean::Case::read(&value[2]), registered: crate::test_lean::Case::read(&value[3]), certain: crate::test_lean::Case::read(&value[4]), exited: crate::test_lean::Case::read(&value[5]), over: crate::test_lean::Case::read(&value[6]), resting: crate::test_lean::Case::read(&value[7]), dirty: crate::test_lean::Case::read(&value[8]) }
    }
    fn show(&self) -> serde_json::Value {
        serde_json::json!([crate::test_lean::Case::show(&self.gone), crate::test_lean::Case::show(&self.matching), crate::test_lean::Case::show(&self.marked), crate::test_lean::Case::show(&self.registered), crate::test_lean::Case::show(&self.certain), crate::test_lean::Case::show(&self.exited), crate::test_lean::Case::show(&self.over), crate::test_lean::Case::show(&self.resting), crate::test_lean::Case::show(&self.dirty)])
    }
}

#[cfg(test)]
#[rustfmt::skip]
impl crate::test_lean::Case for Act {
    fn read(value: &serde_json::Value) -> Self {
        match value[0].as_str().unwrap() {
            "Wait" => Self::Wait,
            "Register" => Self::Register,
            "Exit" => Self::Exit,
            "Close" => Self::Close,
            "Release" => Self::Release,
            "Keep" => Self::Keep,
            other => panic!("{other}"),
        }
    }
    fn show(&self) -> serde_json::Value {
        match self {
            Self::Wait => serde_json::json!(["Wait"]),
            Self::Register => serde_json::json!(["Register"]),
            Self::Exit => serde_json::json!(["Exit"]),
            Self::Close => serde_json::json!(["Close"]),
            Self::Release => serde_json::json!(["Release"]),
            Self::Keep => serde_json::json!(["Keep"]),
        }
    }
}

#[cfg(test)]
#[rustfmt::skip]
pub fn rule(name: &str, args: &[serde_json::Value]) -> Option<serde_json::Value> {
    use crate::test_lean::Case;
    Some(match name {
        "over" => over(Case::read(&args[0]), Case::read(&args[1]), Case::read(&args[2])).show(),
        "act" => act(&<Facts>::read(&args[0])).show(),
        _ => return None,
    })
}
