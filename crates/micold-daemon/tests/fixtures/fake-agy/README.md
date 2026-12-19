# fake-agy

`agy` is a POSIX shell script that stands in for Google's Antigravity CLI in tests (#2740 T002). It
speaks `agy acp` (JSON-RPC 2.0 over stdio), fakes `agy login --no-browser` and `agy --version`
(1.5.25), and logs every request line it reads to `$FAKE_AGY_LOG`. Switches: see the script header.

**Not verified against the real binary.** The exchange is hand-written from
`specs/2740-antigravity-cli/contracts/agy-acp.md` (itself unverified, from the ACP spec and Orca's
dialect). When the T001 spike records real traffic, re-check this script against those recordings:
the method set, `initialize` result, `session/update` shapes, `-32000`/`-32002` errors, the login
link line and the login file name (`oauth_creds.json` here is a placeholder).

Put it on a `PATH` as `agy` (copy or symlink) to use it as the CLI; `fake_agy.rs` runs it as
`sh agy ...`.
