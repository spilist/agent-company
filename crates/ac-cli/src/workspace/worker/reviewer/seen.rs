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
        let route = format!("state?thread={}", args.thread);
        let remote = client::call(&args.endpoint, &args.key, &route, None).and_then(|view| {
            if view["thread"] != args.thread {
                return Err("Workspace server did not narrow this thread read".into());
            }
            Ok(view)
        });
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
            Some(comment) => comment["body"]
                .as_str()
                .map_or(Seen::Unreadable, |body| Seen::Body(body.to_owned())),
            None => Seen::Absent,
        }
    }
}
