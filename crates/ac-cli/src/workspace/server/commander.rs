use super::{Actor, ApiResult, App, blocking};
use axum::{
    Json,
    extract::{Extension, Query, State},
    http::StatusCode,
};
use serde_json::{Value, json};
use std::sync::Arc;

pub(super) async fn hook_replies(
    State(app): State<Arc<App>>,
    Extension(actor): Extension<Actor>,
    Json(claim): Json<Value>,
) -> ApiResult {
    let provider = claim["session"].as_str().unwrap_or_default().to_owned();
    let peer_replies = claim["peer_replies"] == true;
    let text = claim["text"].as_str().map(str::to_owned);
    blocking(move || {
        let mut answer = app.replies(actor.0.clone(), provider, peer_replies)?;
        if let Some(text) = text
            && answer["owed"].as_array().is_some_and(Vec::is_empty)
        {
            answer["commander_action"] =
                match crate::workspace::delivery::commander_action(&app.root, &actor.0, &text) {
                    Ok(action) => action,
                    Err(error) => json!({"required": false, "error": error.to_string()}),
                };
        }
        Ok(answer)
    })
    .await
}

#[derive(serde::Deserialize)]
pub(super) struct SecretReveal {
    question: String,
    #[serde(default)]
    step: crate::workspace::vault::question_secret::Step,
}

/// A refusal names where the reveal stands (`none`, `issued` or `shown`) beside the error, so a
/// card that read an older snapshot can offer the step that will succeed.
pub(super) async fn secret_reveal(
    State(app): State<Arc<App>>,
    Extension(actor): Extension<Actor>,
    Json(input): Json<SecretReveal>,
) -> ApiResult {
    use crate::workspace::vault::question_secret::{Refused, reveal};
    if actor.0 != "commander" {
        return Err((
            StatusCode::FORBIDDEN,
            Json(json!({"error":"Only the commander can reveal a secret"})),
        ));
    }
    let Json(answer) =
        blocking(
            move || match reveal(&app.root, &actor.0, &input.question, input.step) {
                Err(e) => match e.downcast_ref::<Refused>() {
                    Some(r) => Ok(json!({"refused": r.message, "reveal": r.reveal})),
                    None => Err(e),
                },
                other => other,
            },
        )
        .await?;
    match answer.get("refused") {
        Some(error) => Err((
            StatusCode::CONFLICT,
            Json(json!({"error": error, "reveal": answer["reveal"]})),
        )),
        None => Ok(Json(answer)),
    }
}

#[derive(serde::Deserialize)]
pub(super) struct QuestionContext {
    thread: String,
}

pub(super) async fn question_context(
    State(app): State<Arc<App>>,
    Extension(actor): Extension<Actor>,
    Query(QuestionContext { thread }): Query<QuestionContext>,
) -> ApiResult {
    blocking(move || {
        use crate::workspace::conversation::{latest_question, question};
        crate::journal::store::validate_key(&thread)?;
        let mut db = crate::storage::read_database(&app.root.join("journal.sqlite3"))?;
        let tx = db.transaction()?;
        crate::workspace::store::schema(&tx)?;
        let basis = crate::workspace::threads::basis(&tx, &thread)?;
        let mut id = latest_question(&tx, &thread)?;
        let mut state = id
            .as_deref()
            .map(|k| question(&tx, k, Some(&actor.0)).map(|q| q.state))
            .transpose()?;
        if state != Some(crate::workspace::board::generated::Asking::Stale) {
            let ids = tx
                .prepare(
                    "SELECT id FROM workspace_questions WHERE thread=?1 ORDER BY sequence DESC",
                )?
                .query_map([&thread], |row| row.get::<_, String>(0))?
                .collect::<rusqlite::Result<Vec<_>>>()?;
            for candidate in ids {
                let view = question(&tx, &candidate, Some(&actor.0))?;
                if view.state == crate::workspace::board::generated::Asking::Stale {
                    id = Some(candidate);
                    state = Some(view.state);
                    break;
                }
            }
        }
        Ok(json!({"basis":basis, "id":id, "state":state}))
    })
    .await
}
