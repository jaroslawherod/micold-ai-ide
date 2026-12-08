# Quickstart

## A. Provider route
1. Put a Vertex service-account JSON at `/tmp/sa.json`; set `provider = "vertex"`, `provider_file`, and `env` region and project in the daemon config.
2. Reload: `micold-daemon config check` shows the provider and the path, no content.
3. Start a Claude session; the fake or real `claude` sees `CLAUDE_CODE_USE_VERTEX=1` and `GOOGLE_APPLICATION_CREDENTIALS=/tmp/sa.json`.
4. Combine with `api_key_file`: the load is refused as exclusive.

## B. Visual pass
Settings, Daemons: a signed-in daemon shows "signed in" and the method; a signed-out one shows "not signed in" and the docs link; with the binary removed, "unknown: not installed". After 5 minutes the check time and a refresh button show; refresh updates the row. Repeat in Chromium, Firefox, Safari.

## C. Notice
Fail a session start with `authentication_failed`: the transcript notice carries the docs link.
