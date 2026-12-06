use super::{native, types::*};
use axum::{
    body::{Body, Bytes},
    http::{HeaderValue, Request},
    response::Response,
};
use http_body::{Body as HttpBody, Frame, SizeHint};
use std::{
    fs::File,
    pin::Pin,
    task::{Context, Poll},
};
use tower_http::services::ServeFile;

struct RetainedBody {
    body: Pin<Box<Body>>,
    _file: File,
}
impl HttpBody for RetainedBody {
    type Data = Bytes;
    type Error = axum::Error;
    fn poll_frame(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
    ) -> Poll<Option<std::result::Result<Frame<Bytes>, axum::Error>>> {
        self.get_mut().body.as_mut().poll_frame(cx)
    }
    fn is_end_stream(&self) -> bool {
        self.body.is_end_stream()
    }
    fn size_hint(&self) -> SizeHint {
        self.body.size_hint()
    }
}

pub async fn respond(
    file: File,
    entry: &Entry,
    download: bool,
    request: Request<Body>,
) -> Result<Response> {
    if !file.metadata().map_err(Error::io)?.is_file() {
        return Err(Error::unsupported());
    }
    let attachment = download || matches!(entry.kind, Kind::Download | Kind::Unsupported);
    let mime = if attachment {
        "application/octet-stream"
    } else {
        &entry.mime
    }
    .parse()
    .map_err(|_| Error::unsupported())?;
    let mut service =
        ServeFile::new_with_mime(native::alias(&file), &mime).ignore_multi_range_requests(true);
    let response = service
        .try_call(request)
        .await
        .map_err(|_| Error::unavailable())?;
    let (parts, body) = response.into_parts();
    let mut response = Response::from_parts(
        parts,
        Body::new(RetainedBody {
            body: Box::pin(Body::new(body)),
            _file: file,
        }),
    );
    if attachment {
        let value = format!("attachment; filename*=UTF-8''{}", encode(&entry.name));
        response.headers_mut().insert(
            "content-disposition",
            HeaderValue::from_str(&value).map_err(|_| Error::unsupported())?,
        );
        response.headers_mut().insert(
            "content-security-policy",
            HeaderValue::from_static("sandbox; default-src 'none'"),
        );
    }
    response.headers_mut().insert(
        "x-ac-observation",
        HeaderValue::from_str(&entry.version).map_err(|_| Error::unavailable())?,
    );
    Ok(response)
}
