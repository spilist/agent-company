`seek.webm` is a small local test fixture for the [workspace file viewer](../../Workspace.md#read-machine-files) showing a counter on a green background.
It was recorded with the pinned Playwright Chromium at 64 × 64 pixels for twelve seconds, then stream-copy remuxed with Playwright's `ffmpeg-1013` to retain a seekable WebM index.
The resulting VP9 video is about 32 KiB and contains no real work or personal content.
The browser test uses it through the actual authenticated file server, checks native playback and seeking, and observes HTTP 206 ranges.
The [fixture builder](../files-fixture.ts) creates the other disposable formats without adding runtime libraries.
