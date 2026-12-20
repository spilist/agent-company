use super::{Result, check::Args, client};
use serde_json::Value;

pub(super) enum Seen {
    Body(String),
    Absent,
    Unreadable,
}

pub(super) struct Reader<'a> {
    args: &'a Args,
    remote: Result<Value>,
}

impl<'a> Reader<'a> {
    pub(super) fn open(args: &'a Args) -> Self {
        let remote = client::call(&args.endpoint, &args.key, "state", None);
        Reader { args, remote }
    }

    pub(super) fn seen(&self, id: &str) -> Seen {
        let args = self.args;
        let Some(comments) = self
            .remote
            .as_ref()
            .ok()
            .and_then(|view| view["comments"].as_array())
        else {
            return Seen::Unreadable;
        };
        match comments
            .iter()
            .find(|comment| comment["id"] == id && comment["thread"] == args.thread.as_str())
        {
            Some(comment) => comment["amended"]["original"]
                .as_str()
                .or_else(|| comment["body"].as_str())
                .map_or(Seen::Unreadable, |body| Seen::Body(body.to_owned())),
            None => Seen::Absent,
        }
    }
}
