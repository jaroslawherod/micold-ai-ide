# Contract: a daemon's Claude plan usage over `/api/ws` (#2061 M6c2)

Additions to `specs/1732-client-ws-api/contracts/ws-protocol.md`. JSON, snake_case, `type`-tagged.
Each example round-trips in `client_api::messages` tests.

## Request

```json
{"id":1,"type":"get_plan_usage","daemon":"d1"}
```

A read request: the plan usage the daemon's own `Welcome` carries (`plan_usage`, with the settings
`plan_usage_enabled` and `plan_usage_warn_percent`). It changes nothing and uses no daemon wire
message the daemon did not already have, so `PROTOCOL_VERSION` is unchanged. Unknown daemon: code
`not_found`; offline: `daemon_unreachable`.

## Reply

```json
{"id":1,"type":"plan_usage"}
{"id":2,"type":"plan_usage","usage":{"windows":[{"key":"five_hour","name":"5-hour","used_tenths":420,"resets_at":1800000000},{"key":"seven_day","name":"Weekly","used_tenths":835}],"headline":1,"warn_percent":80,"obtained_at":1799990000}}
```

- `usage` is absent while the daemon's plan usage setting is off, no session has reported a reading,
  or every window has reset.
- `windows` are the windows still current, in the source's key order (`UsageReading::current`).
- `headline` indexes `windows`: the highest used percentage, a tie going to the earliest reset.
- `used_tenths` is the used percentage times ten, rounded; above 1000 when over the limit.
- `resets_at` is Unix seconds; absent when the source gave no time.
- `warn_percent` is the daemon's warning threshold, 50 to 100.
- `obtained_at` is when the daemon accepted the reading, Unix seconds.
- `name` is the daemon's name for the window (`5-hour`, `Weekly`, else the key spaced and
  capitalised); the web client translates the two known keys.
