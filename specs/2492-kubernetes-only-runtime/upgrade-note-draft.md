# Upgrade note draft (#2492; M12 ships it)

- **M5a**: the chart default `daemons.mode` is now `pod` (was `sidecar`). An install that sets
  `daemons.count>0` without `daemons.mode` now needs `link.enabled`, `orchestrator.enroll.enabled`,
  `daemons.image`, `daemons.enroll.tokenSecret` and `daemons.enroll.caSha256`, or must set
  `daemons.mode: sidecar` to keep the sidecars. `sidecar` is removed in the release after (M5b, R8).
