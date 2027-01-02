use super::http_util::{Resp, err, header, json_resp, query};
use super::{Http, scan};
use serde_json::json;
use tiny_http::Request;

impl Http {
    pub(super) fn api_sessions_get(&self, req: &Request, url: &str) -> Resp {
        let q = query(url);
        if q.get("read_only").is_some_and(|v| v == "1") {
            return self.api_sessions_read_only();
        }
        if q.contains_key("active") {
            crate::push::note_client_active();
        }
        let is_watcher = q.get("watcher").is_some_and(|v| v == "1");
        let client_tag = q
            .get("etag")
            .map(String::as_str)
            .or_else(|| header(req, "If-None-Match"));
        self.api_sessions(!is_watcher, client_tag)
    }

    fn api_sessions_read_only(&self) -> Resp {
        let Some(list) = scan::read_only(&self.seen) else {
            return err(503, "tmux pane list unavailable");
        };
        json_resp(
            200,
            &json!({
                "host": self.cfg.name,
                "now": crate::now_ms(),
                "sessions": list,
                "source": crate::build_source(),
                "read_only": true,
            }),
        )
    }
}
