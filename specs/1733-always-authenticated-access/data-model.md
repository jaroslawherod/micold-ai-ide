# Data model

Existing (#1948, `micold-core::orchestrator::auth`): `User`, `Identity`, `Invite`, `Bootstrap`, `RefreshToken` (with `family`), `AuthStore`. Changes only where noted.

| Entity | Change | Fields / rules |
|---|---|---|
| `AuthStore` | add `create_local_link(hash, created_at, expires_at)`, `redeem_local_link(hash, at, NewUser) -> UserId` (the owner; creates a local owner in the same transaction when none exists), `invite_by_hash(hash) -> Option<Invite>` (read-only), `redeem_invite_creating(hash, NewUser, Identity, at)` (one transaction: mark redeemed, insert user, link identity; `AlreadyRedeemed` for a loser), `consume_bootstrap_creating_owner(hash, NewUser, Identity, at)` (one transaction; refuses if an owner exists), `set_role_keeping_owner(user, role)` and `remove_user_keeping_owner(user)` (`LastOwner` error, conditional UPDATE/DELETE in SQL, lock in memory), `reset_bootstrap(hash, at)`, `owners() -> u64`, `unlink_identity(provider, subject, user)` | redeem is atomic and once; expiry by server clock; `reset_bootstrap` fails with `OwnerExists`; `unlink_identity` fails if it is the user's last identity |
| `LocalLink` | new (SQL table `local_links`) | `token_hash PK`, `created_at`, `expires_at` (10 min), `redeemed_at?`; hash only |
| `Identity` | `link_identity` checks | refused when `(provider, subject)` already belongs to another user |
| `Bootstrap` | none | `expires_at` derived `created_at + 24 h` at use |
| `RefreshToken` | none | family per sign-in; replay revokes the family (store behaviour) |
| `AccessClaims` | new, not stored | `iss, sub, iat, exp, jti`, header `kid` |
| `KeySet` | new, from files | ordered Ed25519 keys; first signs, all verify |
| `SignInFlow` | new, memory | `state, client_challenge, redirect_uri, invite_hash?, purpose(signin|link), user?(link), provider_nonce, created_at`; single use; 10 min |
| `AuthCode` | new, memory | `hash, flow result (Outcome), challenge, expires 60 s`; single use |
| `Outcome` | new enum | `Existing(UserId) | Invited{role,invite} | Bootstrap | Refused(reason)`; `Refused` carries no identity detail to the client |
| `Principal` | new, per socket | `user, connected_at, token_exp`; role read per message |
| `Secret<T>` | new | redacted `Debug`/`Display`, no `Serialize` |
| Audit actions | new names in existing `SqlAuditStore` | `signin`, `signin_refused`, `refresh_replay`, `invite_create`, `invite_redeem`, `role_change`, `user_remove`, `bootstrap_use`, `bootstrap_reset`, `identity_link`, `identity_unlink`, `local_link_redeem`; fields: user id, provider, reason code; never a token |

State: invite `pending -> redeemed | expired`; local link and bootstrap code the same; refresh token `active -> rotated(revoked) | expired`.
