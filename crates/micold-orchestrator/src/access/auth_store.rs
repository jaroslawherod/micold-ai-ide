//! `AuthStore` over the SQL database (#1948): users, identities, invites, the bootstrap code,
//! refresh tokens, certificate serials and revocations, enrollments, all of one tenant.
//!
//! Every statement binds `tenant_id`. What must happen once is one compare-and-set `UPDATE`, so
//! exactly one concurrent caller wins; what must happen together (rotate a refresh token, remove a
//! user, redeem an invite) shares one transaction that starts as a write.

use std::future::Future;
use std::sync::Arc;

use micold_core::access::auth::{
    AuthStore, Bootstrap, CertSerial, ClaimError, EnrolledDaemon, EnrollmentRow, GuardError,
    Identity, Invite, NewEnrollment, NewInvite, NewUser, Provider, RedeemError, RedeemRefusal,
    Redemption, RefreshToken, RenewedFrom, ResetError, Revocation, RevokedCert, Role, TokenHash,
    UnlinkError, User, UserId,
};
use micold_core::fleet::record::TenantId;
use micold_core::fleet::store::StoreError;
use micold_core::platform::protocol::routing::WireDaemonId;
use sqlx::any::AnyRow;
use sqlx::{AnyConnection, Row as _};

use crate::platform::store::refusal;
use crate::platform::store::{to_i64, to_u64, StoreHandle};

/// Why a body stopped short of a result: a precondition the caller broke, or a row that does not
/// read back. A database failure is a `sqlx::Error` instead.
enum Fail {
    Refused(String),
    Corrupt(String),
}

type Step<T> = Result<Result<T, Fail>, sqlx::Error>;

fn refuse<T>(reason: impl Into<String>) -> Step<T> {
    Ok(Err(Fail::Refused(reason.into())))
}

fn corrupt(error: impl ToString) -> Fail {
    Fail::Corrupt(error.to_string())
}

/// The guard of a change that may take an owner's role away: another active owner remains.
const ANOTHER_OWNER: &str = "EXISTS (SELECT 1 FROM users o WHERE o.tenant_id = $4 \
    AND o.role = 'owner' AND o.removed_at IS NULL AND o.id <> $5)";

const USER: &str = "id, display_name, role, created_at, removed_at";
const INVITE: &str = "id, token_hash, role, email, created_by, created_at, expires_at, \
    redeemed_by, redeemed_at";
const ENROLLMENT: &str = "token_id, label, bound_daemon_id, created_by, created_at, expires_at, \
    redeemed_daemon_id, redeemed_at, revoked_at";
const ENROLLED: &str = "daemon_id, enrolled_at, token_id, current_serial, current_expires_at, \
    previous_serial, returned_at, revoked_at, revoke_reason";
const REFRESH: &str = "token_hash, user_id, family, issued_at, expires_at, revoked_at";

/// The auth state of one tenant.
pub struct SqlAuthStore {
    db: Arc<StoreHandle>,
    tenant: TenantId,
}

impl SqlAuthStore {
    /// An auth store over `db`, acting within `tenant`.
    pub fn new(db: Arc<StoreHandle>, tenant: TenantId) -> Self {
        Self { db, tenant }
    }

    fn t(&self) -> String {
        self.tenant.as_str().to_owned()
    }

    /// Run a guarded user change: its verdict, or the store's failure.
    fn guarded(
        &self,
        work: impl Future<Output = Step<Result<(), GuardError>>>,
    ) -> Result<(), GuardError> {
        self.run(work)?
    }

    /// Hold every active owner's row for this transaction. The guard statement then sees what the
    /// transaction before it committed (PostgreSQL waits here; SQLite's write lock is global), so
    /// two owners changing each other at once cannot both pass the count.
    async fn lock_owners(&self, tx: &mut AnyConnection) -> Result<(), sqlx::Error> {
        sqlx::query(
            "UPDATE users SET role = role \
             WHERE tenant_id = $1 AND role = 'owner' AND removed_at IS NULL",
        )
        .bind(self.t())
        .execute(tx)
        .await?;
        Ok(())
    }

    /// What a guarded change that touched `changed` rows came to.
    async fn guard_verdict(
        &self,
        tx: &mut AnyConnection,
        id: &UserId,
        changed: u64,
    ) -> Result<Result<(), GuardError>, sqlx::Error> {
        if changed > 0 {
            return Ok(Ok(()));
        }
        let active = sqlx::query(
            "SELECT 1 AS one FROM users WHERE tenant_id = $1 AND id = $2 AND removed_at IS NULL",
        )
        .bind(self.t())
        .bind(id.as_str().to_owned())
        .fetch_optional(tx)
        .await?;
        Ok(Err(if active.is_some() {
            GuardError::LastOwner
        } else {
            GuardError::Unknown
        }))
    }

    fn run<T>(&self, work: impl Future<Output = Step<T>>) -> Result<T, StoreError> {
        match self.db.run(work)? {
            Ok(value) => Ok(value),
            Err(Fail::Refused(reason)) => Err(StoreError::Refused { reason }),
            Err(Fail::Corrupt(reason)) => Err(self.db.corrupt(reason)),
        }
    }
}

fn text(row: &AnyRow, column: &str) -> Result<String, Fail> {
    row.try_get::<String, _>(column).map_err(corrupt)
}

fn opt_text(row: &AnyRow, column: &str) -> Result<Option<String>, Fail> {
    row.try_get::<Option<String>, _>(column).map_err(corrupt)
}

fn time(row: &AnyRow, column: &str) -> Result<u64, Fail> {
    row.try_get::<i64, _>(column).map(to_u64).map_err(corrupt)
}

fn opt_time(row: &AnyRow, column: &str) -> Result<Option<u64>, Fail> {
    row.try_get::<Option<i64>, _>(column)
        .map(|value| value.map(to_u64))
        .map_err(corrupt)
}

fn user_id(value: &str) -> Result<UserId, Fail> {
    UserId::new(value).map_err(corrupt)
}

fn hash_of(row: &AnyRow, column: &str) -> Result<TokenHash, Fail> {
    TokenHash::from_hex(&text(row, column)?).map_err(corrupt)
}

fn role_of(row: &AnyRow) -> Result<Role, Fail> {
    let stored = text(row, "role")?;
    Role::parse(&stored).ok_or_else(|| Fail::Corrupt(format!("role {stored:?}")))
}

fn user_of(row: &AnyRow) -> Result<User, Fail> {
    Ok(User {
        id: user_id(&text(row, "id")?)?,
        display_name: text(row, "display_name")?,
        role: role_of(row)?,
        created_at: time(row, "created_at")?,
        removed_at: opt_time(row, "removed_at")?,
    })
}

fn identity_of(row: &AnyRow) -> Result<Identity, Fail> {
    let stored = text(row, "provider")?;
    Ok(Identity {
        provider: Provider::parse(&stored)
            .ok_or_else(|| Fail::Corrupt(format!("provider {stored:?}")))?,
        subject: text(row, "subject")?,
        user: user_id(&text(row, "user_id")?)?,
        email: opt_text(row, "email")?,
        email_verified: row.try_get::<i64, _>("email_verified").map_err(corrupt)? != 0,
    })
}

fn invite_of(row: &AnyRow) -> Result<Invite, Fail> {
    Ok(Invite {
        id: text(row, "id")?,
        token_hash: hash_of(row, "token_hash")?,
        role: role_of(row)?,
        email: opt_text(row, "email")?,
        created_by: user_id(&text(row, "created_by")?)?,
        created_at: time(row, "created_at")?,
        expires_at: time(row, "expires_at")?,
        redeemed_by: opt_text(row, "redeemed_by")?
            .map(|id| user_id(&id))
            .transpose()?,
        redeemed_at: opt_time(row, "redeemed_at")?,
    })
}

fn refresh_of(row: &AnyRow) -> Result<RefreshToken, Fail> {
    Ok(RefreshToken {
        hash: hash_of(row, "token_hash")?,
        user: user_id(&text(row, "user_id")?)?,
        family: text(row, "family")?,
        issued_at: time(row, "issued_at")?,
        expires_at: time(row, "expires_at")?,
        revoked_at: opt_time(row, "revoked_at")?,
    })
}

fn wire_id(value: &str) -> Result<WireDaemonId, Fail> {
    WireDaemonId::new(value).map_err(corrupt)
}

fn enrollment_of(row: &AnyRow) -> Result<EnrollmentRow, Fail> {
    Ok(EnrollmentRow {
        token_id: text(row, "token_id")?,
        label: opt_text(row, "label")?,
        bound_daemon_id: opt_text(row, "bound_daemon_id")?
            .map(|id| wire_id(&id))
            .transpose()?,
        created_by: opt_text(row, "created_by")?
            .map(|id| user_id(&id))
            .transpose()?,
        created_at: time(row, "created_at")?,
        expires_at: time(row, "expires_at")?,
        used_by_daemon: opt_text(row, "redeemed_daemon_id")?
            .map(|id| wire_id(&id))
            .transpose()?,
        redeemed_at: opt_time(row, "redeemed_at")?,
        revoked_at: opt_time(row, "revoked_at")?,
    })
}

fn enrolled_of(row: &AnyRow) -> Result<EnrolledDaemon, Fail> {
    Ok(EnrolledDaemon {
        daemon_id: wire_id(&text(row, "daemon_id")?)?,
        enrolled_at: time(row, "enrolled_at")?,
        token_id: text(row, "token_id")?,
        current_serial: CertSerial::new(&text(row, "current_serial")?).map_err(corrupt)?,
        current_expires_at: time(row, "current_expires_at")?,
        previous_serial: opt_text(row, "previous_serial")?
            .map(|serial| CertSerial::new(&serial).map_err(corrupt))
            .transpose()?,
        returned_at: opt_time(row, "returned_at")?,
        revoked_at: opt_time(row, "revoked_at")?,
        revoke_reason: opt_text(row, "revoke_reason")?,
    })
}

/// Why a one-shot token (`invites`, `enrollments`) could not be redeemed, from its row.
async fn why_not_redeemable<T>(
    conn: &mut AnyConnection,
    table: &'static str,
    key: &'static str,
    tenant: String,
    hash: &TokenHash,
    what: &str,
) -> Step<T> {
    let row = sqlx::query(&format!(
        "SELECT redeemed_at FROM {table} WHERE tenant_id = $1 AND {key} = $2"
    ))
    .bind(tenant)
    .bind(hash.as_str().to_owned())
    .fetch_optional(conn)
    .await?;
    match row {
        None => refuse(refusal::token_unknown(what)),
        Some(row) => match opt_time(&row, "redeemed_at") {
            Ok(Some(_)) => refuse(refusal::token_redeemed(what)),
            Ok(None) => refuse(refusal::token_expired(what)),
            Err(fail) => Ok(Err(fail)),
        },
    }
}

async fn user_exists(
    conn: &mut AnyConnection,
    tenant: String,
    id: &UserId,
) -> Result<bool, sqlx::Error> {
    Ok(
        sqlx::query("SELECT 1 FROM users WHERE tenant_id = $1 AND id = $2")
            .bind(tenant)
            .bind(id.as_str().to_owned())
            .fetch_optional(conn)
            .await?
            .is_some(),
    )
}

/// A refusal of a claim is [`ClaimError::AlreadyRedeemed`]; any other error is the store's.
fn claim<T>(result: Result<T, StoreError>) -> Result<T, ClaimError> {
    result.map_err(|error| match error {
        StoreError::Refused { .. } => ClaimError::AlreadyRedeemed,
        other => ClaimError::Store(other),
    })
}

/// Inside a claim's transaction: create `user` with `role` and link `identity` to it. Refused
/// when the identity is linked to an active user (another sign-in of it won), so the caller rolls
/// back; a link to a removed user is replaced (a removed person can be invited back).
async fn insert_linked(
    conn: &mut AnyConnection,
    tenant: String,
    user: &NewUser,
    role: Role,
    identity: &Identity,
) -> Step<()> {
    let linked = sqlx::query(
        "SELECT 1 FROM identities i JOIN users u ON u.tenant_id = i.tenant_id AND u.id = i.user_id \
         WHERE i.tenant_id = $1 AND i.provider = $2 AND i.subject = $3 AND u.removed_at IS NULL",
    )
    .bind(tenant.clone())
    .bind(identity.provider.as_str())
    .bind(identity.subject.clone())
    .fetch_optional(&mut *conn)
    .await?;
    if linked.is_some() {
        return refuse("the identity is linked already");
    }
    sqlx::query("DELETE FROM identities WHERE tenant_id = $1 AND provider = $2 AND subject = $3")
        .bind(tenant.clone())
        .bind(identity.provider.as_str())
        .bind(identity.subject.clone())
        .execute(&mut *conn)
        .await?;
    sqlx::query(
        "INSERT INTO users (tenant_id, id, display_name, role, created_at) \
         VALUES ($1, $2, $3, $4, $5)",
    )
    .bind(tenant.clone())
    .bind(user.id.as_str().to_owned())
    .bind(user.display_name.clone())
    .bind(role.as_str())
    .bind(to_i64(user.created_at))
    .execute(&mut *conn)
    .await?;
    sqlx::query(
        "INSERT INTO identities (tenant_id, provider, subject, user_id, email, email_verified) \
         VALUES ($1, $2, $3, $4, $5, $6)",
    )
    .bind(tenant)
    .bind(identity.provider.as_str())
    .bind(identity.subject.clone())
    .bind(user.id.as_str().to_owned())
    .bind(identity.email.clone())
    .bind(i64::from(identity.email_verified))
    .execute(&mut *conn)
    .await?;
    Ok(Ok(()))
}

impl AuthStore for SqlAuthStore {
    fn create_user(&self, user: &NewUser) -> Result<User, StoreError> {
        self.run(async {
            sqlx::query(
                "INSERT INTO users (tenant_id, id, display_name, role, created_at) \
                 VALUES ($1, $2, $3, $4, $5)",
            )
            .bind(self.t())
            .bind(user.id.as_str().to_owned())
            .bind(user.display_name.clone())
            .bind(user.role.as_str())
            .bind(to_i64(user.created_at))
            .execute(self.db.pool())
            .await?;
            Ok(Ok(User {
                id: user.id.clone(),
                display_name: user.display_name.clone(),
                role: user.role,
                created_at: user.created_at,
                removed_at: None,
            }))
        })
    }

    fn user(&self, id: &UserId) -> Result<Option<User>, StoreError> {
        self.run(async {
            let row = sqlx::query(&format!(
                "SELECT {USER} FROM users WHERE tenant_id = $1 AND id = $2"
            ))
            .bind(self.t())
            .bind(id.as_str().to_owned())
            .fetch_optional(self.db.pool())
            .await?;
            Ok(row.as_ref().map(user_of).transpose())
        })
    }

    fn users(&self) -> Result<Vec<User>, StoreError> {
        self.run(async {
            let rows = sqlx::query(&format!(
                "SELECT {USER} FROM users WHERE tenant_id = $1 AND removed_at IS NULL ORDER BY id"
            ))
            .bind(self.t())
            .fetch_all(self.db.pool())
            .await?;
            Ok(rows.iter().map(user_of).collect())
        })
    }

    fn set_role(&self, id: &UserId, role: Role) -> Result<(), StoreError> {
        self.run(async {
            let done = sqlx::query("UPDATE users SET role = $1 WHERE tenant_id = $2 AND id = $3")
                .bind(role.as_str())
                .bind(self.t())
                .bind(id.as_str().to_owned())
                .execute(self.db.pool())
                .await?;
            if done.rows_affected() == 0 {
                return refuse(refusal::user_unknown(id));
            }
            Ok(Ok(()))
        })
    }

    fn remove_user(&self, id: &UserId, at: u64) -> Result<(), StoreError> {
        self.run(async {
            let mut tx = self.db.begin_write().await?;
            let done = sqlx::query(
                "UPDATE users SET removed_at = COALESCE(removed_at, $1) \
                 WHERE tenant_id = $2 AND id = $3",
            )
            .bind(to_i64(at))
            .bind(self.t())
            .bind(id.as_str().to_owned())
            .execute(&mut *tx)
            .await?;
            if done.rows_affected() == 0 {
                return refuse(refusal::user_unknown(id));
            }
            sqlx::query(
                "UPDATE refresh_tokens SET revoked_at = $1 \
                 WHERE tenant_id = $2 AND user_id = $3 AND revoked_at IS NULL",
            )
            .bind(to_i64(at))
            .bind(self.t())
            .bind(id.as_str().to_owned())
            .execute(&mut *tx)
            .await?;
            tx.commit().await?;
            Ok(Ok(()))
        })
    }

    fn set_role_keeping_owner(&self, id: &UserId, role: Role) -> Result<(), GuardError> {
        self.guarded(async {
            let mut tx = self.db.begin_write().await?;
            self.lock_owners(&mut tx).await?;
            let done = if role == Role::Owner {
                sqlx::query(
                    "UPDATE users SET role = $1 \
                     WHERE tenant_id = $2 AND id = $3 AND removed_at IS NULL",
                )
                .bind(role.as_str())
                .bind(self.t())
                .bind(id.as_str().to_owned())
                .execute(&mut *tx)
                .await?
            } else {
                sqlx::query(&format!(
                    "UPDATE users SET role = $1 \
                     WHERE tenant_id = $2 AND id = $3 AND removed_at IS NULL \
                     AND (role <> 'owner' OR {ANOTHER_OWNER})"
                ))
                .bind(role.as_str())
                .bind(self.t())
                .bind(id.as_str().to_owned())
                .bind(self.t())
                .bind(id.as_str().to_owned())
                .execute(&mut *tx)
                .await?
            };
            let verdict = self
                .guard_verdict(&mut tx, id, done.rows_affected())
                .await?;
            tx.commit().await?;
            Ok(Ok(verdict))
        })
    }

    fn remove_user_keeping_owner(&self, id: &UserId, at: u64) -> Result<(), GuardError> {
        self.guarded(async {
            let mut tx = self.db.begin_write().await?;
            self.lock_owners(&mut tx).await?;
            let done = sqlx::query(&format!(
                "UPDATE users SET removed_at = $1 \
                 WHERE tenant_id = $2 AND id = $3 AND removed_at IS NULL \
                 AND (role <> 'owner' OR {ANOTHER_OWNER})"
            ))
            .bind(to_i64(at))
            .bind(self.t())
            .bind(id.as_str().to_owned())
            .bind(self.t())
            .bind(id.as_str().to_owned())
            .execute(&mut *tx)
            .await?;
            let verdict = self
                .guard_verdict(&mut tx, id, done.rows_affected())
                .await?;
            if verdict.is_ok() {
                sqlx::query(
                    "UPDATE refresh_tokens SET revoked_at = $1 \
                     WHERE tenant_id = $2 AND user_id = $3 AND revoked_at IS NULL",
                )
                .bind(to_i64(at))
                .bind(self.t())
                .bind(id.as_str().to_owned())
                .execute(&mut *tx)
                .await?;
            }
            tx.commit().await?;
            Ok(Ok(verdict))
        })
    }

    fn owners(&self) -> Result<u64, StoreError> {
        self.run(async {
            let row = sqlx::query(
                "SELECT count(*) AS n FROM users \
                 WHERE tenant_id = $1 AND role = 'owner' AND removed_at IS NULL",
            )
            .bind(self.t())
            .fetch_one(self.db.pool())
            .await?;
            Ok(row.try_get::<i64, _>("n").map(to_u64).map_err(corrupt))
        })
    }

    fn unlink_identity(
        &self,
        provider: Provider,
        subject: &str,
        user: &UserId,
    ) -> Result<(), UnlinkError> {
        let verdict = self.run(async {
            let mut tx = self.db.begin_write().await?;
            // Hold the user's identity rows, so two unlinks at once cannot take both.
            sqlx::query("UPDATE identities SET email = email WHERE tenant_id = $1 AND user_id = $2")
                .bind(self.t())
                .bind(user.as_str().to_owned())
                .execute(&mut *tx)
                .await?;
            let done = sqlx::query(
                "DELETE FROM identities \
                 WHERE tenant_id = $1 AND provider = $2 AND subject = $3 AND user_id = $4 \
                 AND (SELECT count(*) FROM identities i WHERE i.tenant_id = $5 AND i.user_id = $6) > 1",
            )
            .bind(self.t())
            .bind(provider.as_str())
            .bind(subject.to_owned())
            .bind(user.as_str().to_owned())
            .bind(self.t())
            .bind(user.as_str().to_owned())
            .execute(&mut *tx)
            .await?;
            let verdict = if done.rows_affected() > 0 {
                Ok(())
            } else {
                let row = sqlx::query(
                    "SELECT 1 AS one FROM identities \
                     WHERE tenant_id = $1 AND provider = $2 AND subject = $3 AND user_id = $4",
                )
                .bind(self.t())
                .bind(provider.as_str())
                .bind(subject.to_owned())
                .bind(user.as_str().to_owned())
                .fetch_optional(&mut *tx)
                .await?;
                Err(if row.is_some() {
                    UnlinkError::LastIdentity
                } else {
                    UnlinkError::Unknown
                })
            };
            tx.commit().await?;
            Ok(Ok(verdict))
        })?;
        verdict
    }

    fn reset_bootstrap(&self, hash: &TokenHash, at: u64) -> Result<(), ResetError> {
        let verdict = self.run(async {
            let mut tx = self.db.begin_write().await?;
            let row = sqlx::query(
                "SELECT count(*) AS n FROM users \
                 WHERE tenant_id = $1 AND role = 'owner' AND removed_at IS NULL",
            )
            .bind(self.t())
            .fetch_one(&mut *tx)
            .await?;
            if !matches!(row.try_get::<i64, _>("n"), Ok(0)) {
                return Ok(Ok(Err(ResetError::OwnerExists)));
            }
            sqlx::query(
                "INSERT INTO bootstrap (tenant_id, code_hash, created_at, consumed_at) \
                 VALUES ($1, $2, $3, NULL) \
                 ON CONFLICT (tenant_id) DO UPDATE SET \
                 code_hash = excluded.code_hash, created_at = excluded.created_at, \
                 consumed_at = NULL",
            )
            .bind(self.t())
            .bind(hash.as_str().to_owned())
            .bind(to_i64(at))
            .execute(&mut *tx)
            .await?;
            tx.commit().await?;
            Ok(Ok(Ok(())))
        })?;
        verdict
    }

    fn link_identity(&self, identity: &Identity) -> Result<(), StoreError> {
        self.run(async {
            // The `WHERE` makes a link to another user change nothing; an unknown user is the
            // foreign key's refusal.
            let done = sqlx::query(
                "INSERT INTO identities (tenant_id, provider, subject, user_id, email, email_verified) \
                 VALUES ($1, $2, $3, $4, $5, $6) \
                 ON CONFLICT (tenant_id, provider, subject) DO UPDATE SET \
                 email = excluded.email, email_verified = excluded.email_verified \
                 WHERE identities.user_id = excluded.user_id",
            )
            .bind(self.t())
            .bind(identity.provider.as_str())
            .bind(identity.subject.clone())
            .bind(identity.user.as_str().to_owned())
            .bind(identity.email.clone())
            .bind(i64::from(identity.email_verified))
            .execute(self.db.pool())
            .await?;
            if done.rows_affected() == 0 {
                return refuse("the identity is linked to another user");
            }
            Ok(Ok(()))
        })
    }

    fn identities(&self) -> Result<Vec<Identity>, StoreError> {
        self.run(async {
            let rows = sqlx::query(
                "SELECT i.provider, i.subject, i.user_id, i.email, i.email_verified \
                 FROM identities i JOIN users u ON u.tenant_id = i.tenant_id AND u.id = i.user_id \
                 WHERE i.tenant_id = $1 AND u.removed_at IS NULL \
                 ORDER BY i.user_id, i.provider, i.subject",
            )
            .bind(self.t())
            .fetch_all(self.db.pool())
            .await?;
            Ok(rows.iter().map(identity_of).collect())
        })
    }

    fn user_by_identity(
        &self,
        provider: Provider,
        subject: &str,
    ) -> Result<Option<User>, StoreError> {
        self.run(async {
            let row = sqlx::query(
                "SELECT u.id, u.display_name, u.role, u.created_at, u.removed_at \
                 FROM identities i JOIN users u ON u.tenant_id = i.tenant_id AND u.id = i.user_id \
                 WHERE i.tenant_id = $1 AND i.provider = $2 AND i.subject = $3 \
                 AND u.removed_at IS NULL",
            )
            .bind(self.t())
            .bind(provider.as_str())
            .bind(subject.to_owned())
            .fetch_optional(self.db.pool())
            .await?;
            Ok(row.as_ref().map(user_of).transpose())
        })
    }

    fn create_invite(&self, invite: &NewInvite) -> Result<(), StoreError> {
        self.run(async {
            sqlx::query(
                "INSERT INTO invites \
                 (tenant_id, id, token_hash, role, email, created_by, created_at, expires_at) \
                 VALUES ($1, $2, $3, $4, $5, $6, $7, $8)",
            )
            .bind(self.t())
            .bind(invite.id.clone())
            .bind(invite.token_hash.as_str().to_owned())
            .bind(invite.role.as_str())
            .bind(invite.email.clone())
            .bind(invite.created_by.as_str().to_owned())
            .bind(to_i64(invite.created_at))
            .bind(to_i64(invite.expires_at))
            .execute(self.db.pool())
            .await?;
            Ok(Ok(()))
        })
    }

    fn redeem_invite(&self, hash: &TokenHash, by: &UserId, at: u64) -> Result<Invite, StoreError> {
        self.run(async {
            let mut tx = self.db.begin_write().await?;
            // The redeeming user must exist, like every other user a method names.
            if !user_exists(&mut tx, self.t(), by).await? {
                return refuse(refusal::user_unknown(by));
            }
            let done = sqlx::query(
                "UPDATE invites SET redeemed_by = $1, redeemed_at = $2 \
                 WHERE tenant_id = $3 AND token_hash = $4 AND redeemed_at IS NULL \
                 AND expires_at > $2",
            )
            .bind(by.as_str().to_owned())
            .bind(to_i64(at))
            .bind(self.t())
            .bind(hash.as_str().to_owned())
            .execute(&mut *tx)
            .await?;
            if done.rows_affected() == 0 {
                return why_not_redeemable(
                    &mut tx,
                    "invites",
                    "token_hash",
                    self.t(),
                    hash,
                    "invite",
                )
                .await;
            }
            let row = sqlx::query(&format!(
                "SELECT {INVITE} FROM invites WHERE tenant_id = $1 AND token_hash = $2"
            ))
            .bind(self.t())
            .bind(hash.as_str().to_owned())
            .fetch_one(&mut *tx)
            .await?;
            tx.commit().await?;
            Ok(invite_of(&row))
        })
    }

    fn invite_by_hash(&self, hash: &TokenHash) -> Result<Option<Invite>, StoreError> {
        self.run(async {
            let row = sqlx::query(&format!(
                "SELECT {INVITE} FROM invites WHERE tenant_id = $1 AND token_hash = $2"
            ))
            .bind(self.t())
            .bind(hash.as_str().to_owned())
            .fetch_optional(self.db.pool())
            .await?;
            Ok(row.as_ref().map(invite_of).transpose())
        })
    }

    fn redeem_invite_creating(
        &self,
        hash: &TokenHash,
        user: &NewUser,
        identity: &Identity,
        at: u64,
    ) -> Result<Invite, ClaimError> {
        claim(self.run(async {
            let mut tx = self.db.begin_write().await?;
            // The compare-and-set first: a loser stops here, and dropping the transaction
            // rolls back, so it leaves no row.
            let done = sqlx::query(
                "UPDATE invites SET redeemed_by = $1, redeemed_at = $2 \
                 WHERE tenant_id = $3 AND token_hash = $4 AND redeemed_at IS NULL \
                 AND expires_at > $2",
            )
            .bind(user.id.as_str().to_owned())
            .bind(to_i64(at))
            .bind(self.t())
            .bind(hash.as_str().to_owned())
            .execute(&mut *tx)
            .await?;
            if done.rows_affected() == 0 {
                return refuse("the invite cannot be redeemed");
            }
            let row = sqlx::query(&format!(
                "SELECT {INVITE} FROM invites WHERE tenant_id = $1 AND token_hash = $2"
            ))
            .bind(self.t())
            .bind(hash.as_str().to_owned())
            .fetch_one(&mut *tx)
            .await?;
            let invite = match invite_of(&row) {
                Ok(invite) => invite,
                Err(fail) => return Ok(Err(fail)),
            };
            if let Err(fail) = insert_linked(&mut tx, self.t(), user, invite.role, identity).await?
            {
                return Ok(Err(fail));
            }
            tx.commit().await?;
            Ok(Ok(invite))
        }))
    }

    fn consume_bootstrap_creating_owner(
        &self,
        hash: &TokenHash,
        user: &NewUser,
        identity: &Identity,
        at: u64,
        set_after: u64,
    ) -> Result<(), ClaimError> {
        claim(self.run(async {
            let mut tx = self.db.begin_write().await?;
            let done = sqlx::query(
                "UPDATE bootstrap SET consumed_at = $1 \
                 WHERE tenant_id = $2 AND code_hash = $3 AND consumed_at IS NULL \
                 AND created_at > $4 AND NOT EXISTS (SELECT 1 FROM users \
                 WHERE tenant_id = $2 AND role = 'owner' AND removed_at IS NULL)",
            )
            .bind(to_i64(at))
            .bind(self.t())
            .bind(hash.as_str().to_owned())
            .bind(to_i64(set_after))
            .execute(&mut *tx)
            .await?;
            if done.rows_affected() == 0 {
                return refuse("the bootstrap code cannot be used");
            }
            if let Err(fail) = insert_linked(&mut tx, self.t(), user, Role::Owner, identity).await?
            {
                return Ok(Err(fail));
            }
            tx.commit().await?;
            Ok(Ok(()))
        }))
    }

    fn set_bootstrap(&self, hash: &TokenHash, at: u64) -> Result<(), StoreError> {
        self.run(async {
            let done = sqlx::query(
                "INSERT INTO bootstrap (tenant_id, code_hash, created_at, consumed_at) \
                 VALUES ($1, $2, $3, NULL) \
                 ON CONFLICT (tenant_id) DO UPDATE SET \
                 code_hash = excluded.code_hash, created_at = excluded.created_at \
                 WHERE bootstrap.consumed_at IS NULL",
            )
            .bind(self.t())
            .bind(hash.as_str().to_owned())
            .bind(to_i64(at))
            .execute(self.db.pool())
            .await?;
            if done.rows_affected() == 0 {
                return refuse(refusal::BOOTSTRAP_ALREADY_CONSUMED);
            }
            Ok(Ok(()))
        })
    }

    fn bootstrap(&self) -> Result<Option<Bootstrap>, StoreError> {
        self.run(async {
            let row = sqlx::query(
                "SELECT code_hash, created_at, consumed_at FROM bootstrap WHERE tenant_id = $1",
            )
            .bind(self.t())
            .fetch_optional(self.db.pool())
            .await?;
            Ok(row
                .map(|row| {
                    Ok(Bootstrap {
                        code_hash: hash_of(&row, "code_hash")?,
                        created_at: time(&row, "created_at")?,
                        consumed_at: opt_time(&row, "consumed_at")?,
                    })
                })
                .transpose())
        })
    }

    fn consume_bootstrap(&self, hash: &TokenHash, at: u64) -> Result<(), StoreError> {
        self.run(async {
            let mut tx = self.db.begin_write().await?;
            let done = sqlx::query(
                "UPDATE bootstrap SET consumed_at = $1 \
                 WHERE tenant_id = $2 AND code_hash = $3 AND consumed_at IS NULL",
            )
            .bind(to_i64(at))
            .bind(self.t())
            .bind(hash.as_str().to_owned())
            .execute(&mut *tx)
            .await?;
            if done.rows_affected() == 0 {
                let row = sqlx::query("SELECT consumed_at FROM bootstrap WHERE tenant_id = $1")
                    .bind(self.t())
                    .fetch_optional(&mut *tx)
                    .await?;
                return match row {
                    None => refuse(refusal::BOOTSTRAP_NOT_SET),
                    Some(row) if matches!(opt_time(&row, "consumed_at"), Ok(Some(_))) => {
                        refuse(refusal::BOOTSTRAP_CONSUMED)
                    }
                    Some(_) => refuse(refusal::BOOTSTRAP_MISMATCH),
                };
            }
            tx.commit().await?;
            Ok(Ok(()))
        })
    }

    fn put_refresh(&self, token: &RefreshToken) -> Result<(), StoreError> {
        self.run(async {
            insert_refresh(self.db.pool().acquire().await?.as_mut(), self.t(), token).await?;
            Ok(Ok(()))
        })
    }

    fn rotate_refresh(
        &self,
        old: &TokenHash,
        new: &RefreshToken,
        at: u64,
    ) -> Result<(), StoreError> {
        self.run(async {
            let mut tx = self.db.begin_write().await?;
            let row = sqlx::query(
                "SELECT family, expires_at, revoked_at FROM refresh_tokens \
                 WHERE tenant_id = $1 AND token_hash = $2",
            )
            .bind(self.t())
            .bind(old.as_str().to_owned())
            .fetch_optional(&mut *tx)
            .await?;
            let Some(row) = row else {
                return refuse("the refresh token is unknown");
            };
            let (family, expires_at, revoked_at) = match (
                text(&row, "family"),
                time(&row, "expires_at"),
                opt_time(&row, "revoked_at"),
            ) {
                (Ok(family), Ok(expires_at), Ok(revoked_at)) => (family, expires_at, revoked_at),
                (Err(fail), _, _) | (_, Err(fail), _) | (_, _, Err(fail)) => return Ok(Err(fail)),
            };
            if revoked_at.is_some() {
                // A revoked token came back: someone holds a copy. The family's revocation is the
                // point of this call, so it is committed, and the caller is then refused.
                sqlx::query(
                    "UPDATE refresh_tokens SET revoked_at = $1 \
                     WHERE tenant_id = $2 AND family = $3 AND revoked_at IS NULL",
                )
                .bind(to_i64(at))
                .bind(self.t())
                .bind(family)
                .execute(&mut *tx)
                .await?;
                tx.commit().await?;
                return refuse("the refresh token was revoked; its family is revoked");
            }
            if at >= expires_at {
                return refuse("the refresh token has expired");
            }
            sqlx::query(
                "UPDATE refresh_tokens SET revoked_at = $1 WHERE tenant_id = $2 AND token_hash = $3",
            )
            .bind(to_i64(at))
            .bind(self.t())
            .bind(old.as_str().to_owned())
            .execute(&mut *tx)
            .await?;
            // A duplicate hash or an unknown user is the constraint's refusal, and rolls the
            // revocation of `old` back with it.
            insert_refresh(&mut tx, self.t(), new).await?;
            tx.commit().await?;
            Ok(Ok(()))
        })
    }

    fn revoke_refresh_for(&self, user: &UserId, at: u64) -> Result<u64, StoreError> {
        self.run(async {
            let done = sqlx::query(
                "UPDATE refresh_tokens SET revoked_at = $1 \
                 WHERE tenant_id = $2 AND user_id = $3 AND revoked_at IS NULL",
            )
            .bind(to_i64(at))
            .bind(self.t())
            .bind(user.as_str().to_owned())
            .execute(self.db.pool())
            .await?;
            Ok(Ok(done.rows_affected()))
        })
    }

    fn revoke_family(&self, family: &str, at: u64) -> Result<u64, StoreError> {
        self.run(async {
            let done = sqlx::query(
                "UPDATE refresh_tokens SET revoked_at = $1 \
                 WHERE tenant_id = $2 AND family = $3 AND revoked_at IS NULL",
            )
            .bind(to_i64(at))
            .bind(self.t())
            .bind(family.to_owned())
            .execute(self.db.pool())
            .await?;
            Ok(Ok(done.rows_affected()))
        })
    }

    fn create_local_link(
        &self,
        hash: &TokenHash,
        created_at: u64,
        expires_at: u64,
    ) -> Result<(), StoreError> {
        self.run(async {
            // Spent and expired links are of no use any more: the table stays small.
            sqlx::query(
                "DELETE FROM local_links WHERE tenant_id = $1 \
                 AND (redeemed_at IS NOT NULL OR expires_at <= $2)",
            )
            .bind(self.t())
            .bind(to_i64(created_at))
            .execute(self.db.pool())
            .await?;
            sqlx::query(
                "INSERT INTO local_links (tenant_id, token_hash, created_at, expires_at) \
                 VALUES ($1, $2, $3, $4)",
            )
            .bind(self.t())
            .bind(hash.as_str().to_owned())
            .bind(to_i64(created_at))
            .bind(to_i64(expires_at))
            .execute(self.db.pool())
            .await?;
            Ok(Ok(()))
        })
    }

    fn redeem_local_link(
        &self,
        hash: &TokenHash,
        at: u64,
        new_owner: &NewUser,
    ) -> Result<UserId, StoreError> {
        self.run(async {
            let mut tx = self.db.begin_write().await?;
            let done = sqlx::query(
                "UPDATE local_links SET redeemed_at = $1 \
                 WHERE tenant_id = $2 AND token_hash = $3 AND redeemed_at IS NULL \
                 AND expires_at > $1",
            )
            .bind(to_i64(at))
            .bind(self.t())
            .bind(hash.as_str().to_owned())
            .execute(&mut *tx)
            .await?;
            if done.rows_affected() == 0 {
                return why_not_redeemable(
                    &mut tx,
                    "local_links",
                    "token_hash",
                    self.t(),
                    hash,
                    "local link",
                )
                .await;
            }
            let owner = sqlx::query(
                "SELECT id FROM users WHERE tenant_id = $1 AND role = 'owner' \
                 AND removed_at IS NULL ORDER BY created_at, id LIMIT 1",
            )
            .bind(self.t())
            .fetch_optional(&mut *tx)
            .await?;
            let id = match owner {
                Some(row) => match text(&row, "id").and_then(|id| user_id(&id)) {
                    Ok(id) => id,
                    Err(fail) => return Ok(Err(fail)),
                },
                None => {
                    sqlx::query(
                        "INSERT INTO users (tenant_id, id, display_name, role, created_at) \
                         VALUES ($1, $2, $3, 'owner', $4)",
                    )
                    .bind(self.t())
                    .bind(new_owner.id.as_str().to_owned())
                    .bind(new_owner.display_name.clone())
                    .bind(to_i64(new_owner.created_at))
                    .execute(&mut *tx)
                    .await?;
                    new_owner.id.clone()
                }
            };
            tx.commit().await?;
            Ok(Ok(id))
        })
    }

    fn refresh(&self, hash: &TokenHash) -> Result<Option<RefreshToken>, StoreError> {
        self.run(async {
            let row = sqlx::query(&format!(
                "SELECT {REFRESH} FROM refresh_tokens WHERE tenant_id = $1 AND token_hash = $2"
            ))
            .bind(self.t())
            .bind(hash.as_str().to_owned())
            .fetch_optional(self.db.pool())
            .await?;
            Ok(row.as_ref().map(refresh_of).transpose())
        })
    }

    fn record_serial(
        &self,
        serial: &CertSerial,
        daemon: &WireDaemonId,
        issued: u64,
        expires: u64,
    ) -> Result<(), StoreError> {
        self.run(async {
            sqlx::query(
                "INSERT INTO cert_serials (tenant_id, serial, daemon_id, issued_at, expires_at) \
                 VALUES ($1, $2, $3, $4, $5)",
            )
            .bind(self.t())
            .bind(serial.as_str().to_owned())
            .bind(daemon.as_str().to_owned())
            .bind(to_i64(issued))
            .bind(to_i64(expires))
            .execute(self.db.pool())
            .await?;
            Ok(Ok(()))
        })
    }

    fn revoke_serial(&self, serial: &CertSerial, at: u64, reason: &str) -> Result<(), StoreError> {
        self.run(async {
            sqlx::query(
                "INSERT INTO cert_revocations (tenant_id, serial, revoked_at, reason) \
                 VALUES ($1, $2, $3, $4) ON CONFLICT (tenant_id, serial) DO NOTHING",
            )
            .bind(self.t())
            .bind(serial.as_str().to_owned())
            .bind(to_i64(at))
            .bind(reason.to_owned())
            .execute(self.db.pool())
            .await?;
            Ok(Ok(()))
        })
    }

    fn is_revoked(&self, serial: &CertSerial) -> Result<bool, StoreError> {
        self.run(async {
            let row =
                sqlx::query("SELECT 1 FROM cert_revocations WHERE tenant_id = $1 AND serial = $2")
                    .bind(self.t())
                    .bind(serial.as_str().to_owned())
                    .fetch_optional(self.db.pool())
                    .await?;
            Ok(Ok(row.is_some()))
        })
    }

    fn revocations(&self) -> Result<Vec<Revocation>, StoreError> {
        self.run(async {
            let rows = sqlx::query(
                "SELECT serial, revoked_at, reason FROM cert_revocations \
                 WHERE tenant_id = $1 ORDER BY revoked_at, serial",
            )
            .bind(self.t())
            .fetch_all(self.db.pool())
            .await?;
            Ok(rows
                .iter()
                .map(|row| {
                    Ok(Revocation {
                        serial: CertSerial::new(&text(row, "serial")?).map_err(corrupt)?,
                        revoked_at: time(row, "revoked_at")?,
                        reason: text(row, "reason")?,
                    })
                })
                .collect())
        })
    }

    fn create_enrollment(&self, enrollment: &NewEnrollment) -> Result<(), StoreError> {
        self.run(async {
            sqlx::query(
                "INSERT INTO enrollments (tenant_id, token_hash, token_id, label, bound_daemon_id, \
                 created_by, created_at, expires_at) VALUES ($1, $2, $3, $4, $5, $6, $7, $8)",
            )
            .bind(self.t())
            .bind(enrollment.token_hash.as_str().to_owned())
            .bind(enrollment.token_id.clone())
            .bind(enrollment.label.clone())
            .bind(
                enrollment
                    .bound_daemon_id
                    .as_ref()
                    .map(|id| id.as_str().to_owned()),
            )
            .bind(enrollment.created_by.as_ref().map(|user| user.as_str().to_owned()))
            .bind(to_i64(enrollment.created_at))
            .bind(to_i64(enrollment.expires_at))
            .execute(self.db.pool())
            .await?;
            Ok(Ok(()))
        })
    }

    fn enrollment_by_hash(&self, hash: &TokenHash) -> Result<Option<EnrollmentRow>, StoreError> {
        self.run(async {
            let row = sqlx::query(&format!(
                "SELECT {ENROLLMENT} FROM enrollments WHERE tenant_id = $1 AND token_hash = $2"
            ))
            .bind(self.t())
            .bind(hash.as_str().to_owned())
            .fetch_optional(self.db.pool())
            .await?;
            Ok(row.as_ref().map(enrollment_of).transpose())
        })
    }

    fn enrollments(&self) -> Result<Vec<EnrollmentRow>, StoreError> {
        self.run(async {
            let rows = sqlx::query(&format!(
                "SELECT {ENROLLMENT} FROM enrollments WHERE tenant_id = $1 \
                 ORDER BY created_at DESC, token_id DESC"
            ))
            .bind(self.t())
            .fetch_all(self.db.pool())
            .await?;
            Ok(rows.iter().map(enrollment_of).collect())
        })
    }

    fn revoke_enrollment(&self, token_id: &str, at: u64) -> Result<(), StoreError> {
        self.run(async {
            let mut tx = self.db.begin_write().await?;
            let done = sqlx::query(
                "UPDATE enrollments SET revoked_at = $1 WHERE tenant_id = $2 AND token_id = $3 \
                 AND redeemed_at IS NULL AND revoked_at IS NULL",
            )
            .bind(to_i64(at))
            .bind(self.t())
            .bind(token_id.to_owned())
            .execute(&mut *tx)
            .await?;
            if done.rows_affected() == 0 {
                let row = sqlx::query(
                    "SELECT redeemed_at FROM enrollments WHERE tenant_id = $1 AND token_id = $2",
                )
                .bind(self.t())
                .bind(token_id.to_owned())
                .fetch_optional(&mut *tx)
                .await?;
                return match row {
                    None => refuse(refusal::token_unknown("enrollment")),
                    Some(row) => match opt_time(&row, "redeemed_at") {
                        Ok(Some(_)) => refuse(refusal::token_redeemed("enrollment")),
                        // Revoked before: the first revocation stays.
                        Ok(None) => Ok(Ok(())),
                        Err(fail) => Ok(Err(fail)),
                    },
                };
            }
            tx.commit().await?;
            Ok(Ok(()))
        })
    }

    fn redeem_enrollment_issuing(
        &self,
        hash: &TokenHash,
        redemption: &Redemption,
        at: u64,
    ) -> Result<(), RedeemError> {
        let outcome = self.run(async {
            let mut tx = self.db.begin_write().await?;
            let daemon = redemption.daemon.as_str().to_owned();
            let done = sqlx::query(
                "UPDATE enrollments SET redeemed_daemon_id = $1, redeemed_at = $2 \
                 WHERE tenant_id = $3 AND token_hash = $4 AND redeemed_at IS NULL \
                 AND revoked_at IS NULL AND expires_at > $2 \
                 AND (bound_daemon_id IS NULL OR bound_daemon_id = $1)",
            )
            .bind(daemon.clone())
            .bind(to_i64(at))
            .bind(self.t())
            .bind(hash.as_str().to_owned())
            .execute(&mut *tx)
            .await?;
            if done.rows_affected() == 0 {
                let row = sqlx::query(&format!(
                    "SELECT {ENROLLMENT} FROM enrollments WHERE tenant_id = $1 AND token_hash = $2"
                ))
                .bind(self.t())
                .bind(hash.as_str().to_owned())
                .fetch_optional(&mut *tx)
                .await?;
                let refusal = match row.as_ref().map(enrollment_of).transpose() {
                    Err(fail) => return Ok(Err(fail)),
                    Ok(None) => RedeemRefusal::Unknown,
                    Ok(Some(row)) if row.revoked_at.is_some() => RedeemRefusal::Revoked,
                    Ok(Some(row)) if row.redeemed_at.is_some() => RedeemRefusal::Spent,
                    Ok(Some(row)) if at >= row.expires_at => RedeemRefusal::Expired,
                    Ok(Some(_)) => RedeemRefusal::IdMismatch,
                };
                return Ok(Ok(Err(refusal)));
            }
            let token = sqlx::query(
                "SELECT token_id FROM enrollments WHERE tenant_id = $1 AND token_hash = $2",
            )
            .bind(self.t())
            .bind(hash.as_str().to_owned())
            .fetch_one(&mut *tx)
            .await?;
            let token_id = match text(&token, "token_id") {
                Ok(id) => id,
                Err(fail) => return Ok(Err(fail)),
            };
            let exists = sqlx::query(
                "SELECT 1 FROM enrolled_daemons WHERE tenant_id = $1 AND daemon_id = $2",
            )
            .bind(self.t())
            .bind(daemon.clone())
            .fetch_optional(&mut *tx)
            .await?;
            if exists.is_some() {
                // The transaction drops without committing: the token stays unspent.
                return Ok(Ok(Err(RedeemRefusal::DaemonExists)));
            }
            sqlx::query(
                "INSERT INTO enrolled_daemons (tenant_id, daemon_id, enrolled_at, token_id, \
                 current_serial, current_expires_at) VALUES ($1, $2, $3, $4, $5, $6)",
            )
            .bind(self.t())
            .bind(daemon.clone())
            .bind(to_i64(at))
            .bind(token_id)
            .bind(redemption.serial.as_str().to_owned())
            .bind(to_i64(redemption.expires_at))
            .execute(&mut *tx)
            .await?;
            insert_serial(
                &mut tx,
                self.t(),
                &daemon,
                redemption.serial.as_str(),
                redemption.issued_at,
                redemption.expires_at,
            )
            .await?;
            tx.commit().await?;
            Ok(Ok(Ok(())))
        })?;
        outcome.map_err(RedeemError::Refused)
    }

    fn enrolled_daemon(&self, id: &WireDaemonId) -> Result<Option<EnrolledDaemon>, StoreError> {
        self.run(async {
            let row = sqlx::query(&format!(
                "SELECT {ENROLLED} FROM enrolled_daemons WHERE tenant_id = $1 AND daemon_id = $2"
            ))
            .bind(self.t())
            .bind(id.as_str().to_owned())
            .fetch_optional(self.db.pool())
            .await?;
            Ok(row.as_ref().map(enrolled_of).transpose())
        })
    }

    fn enrolled_daemons(&self) -> Result<Vec<EnrolledDaemon>, StoreError> {
        self.run(async {
            let rows = sqlx::query(&format!(
                "SELECT {ENROLLED} FROM enrolled_daemons WHERE tenant_id = $1 ORDER BY daemon_id"
            ))
            .bind(self.t())
            .fetch_all(self.db.pool())
            .await?;
            Ok(rows.iter().map(enrolled_of).collect())
        })
    }

    fn revoke_daemon(
        &self,
        id: &WireDaemonId,
        at: u64,
        reason: &str,
    ) -> Result<Vec<CertSerial>, StoreError> {
        self.run(async {
            let mut tx = self.db.begin_write().await?;
            let done = sqlx::query(
                "UPDATE enrolled_daemons SET revoked_at = $1, revoke_reason = $2 \
                 WHERE tenant_id = $3 AND daemon_id = $4 AND revoked_at IS NULL",
            )
            .bind(to_i64(at))
            .bind(reason.to_owned())
            .bind(self.t())
            .bind(id.as_str().to_owned())
            .execute(&mut *tx)
            .await?;
            if done.rows_affected() == 0 {
                let known = sqlx::query(
                    "SELECT 1 FROM enrolled_daemons WHERE tenant_id = $1 AND daemon_id = $2",
                )
                .bind(self.t())
                .bind(id.as_str().to_owned())
                .fetch_optional(&mut *tx)
                .await?;
                return if known.is_some() {
                    Ok(Ok(Vec::new()))
                } else {
                    refuse("the daemon never enrolled")
                };
            }
            let live = sqlx::query(
                "SELECT serial FROM cert_serials WHERE tenant_id = $1 AND daemon_id = $2 \
                 AND expires_at > $3 ORDER BY serial",
            )
            .bind(self.t())
            .bind(id.as_str().to_owned())
            .bind(to_i64(at))
            .fetch_all(&mut *tx)
            .await?;
            let mut revoked = Vec::new();
            for row in &live {
                let serial =
                    match text(row, "serial").and_then(|s| CertSerial::new(&s).map_err(corrupt)) {
                        Ok(serial) => serial,
                        Err(fail) => return Ok(Err(fail)),
                    };
                sqlx::query(
                    "INSERT INTO cert_revocations (tenant_id, serial, revoked_at, reason) \
                     VALUES ($1, $2, $3, $4) ON CONFLICT (tenant_id, serial) DO NOTHING",
                )
                .bind(self.t())
                .bind(serial.as_str().to_owned())
                .bind(to_i64(at))
                .bind(reason.to_owned())
                .execute(&mut *tx)
                .await?;
                revoked.push(serial);
            }
            tx.commit().await?;
            Ok(Ok(revoked))
        })
    }

    fn revoked_since(&self, since: u64) -> Result<Vec<RevokedCert>, StoreError> {
        self.run(async {
            let rows = sqlx::query(
                "SELECT r.serial AS serial, r.revoked_at AS revoked_at, s.daemon_id AS daemon_id \
                 FROM cert_revocations r LEFT JOIN cert_serials s \
                 ON s.tenant_id = r.tenant_id AND s.serial = r.serial \
                 WHERE r.tenant_id = $1 AND r.revoked_at >= $2 ORDER BY r.revoked_at, r.serial",
            )
            .bind(self.t())
            .bind(to_i64(since))
            .fetch_all(self.db.pool())
            .await?;
            Ok(rows
                .iter()
                .map(|row| {
                    Ok(RevokedCert {
                        serial: CertSerial::new(&text(row, "serial")?).map_err(corrupt)?,
                        daemon_id: opt_text(row, "daemon_id")?
                            .map(|id| wire_id(&id))
                            .transpose()?,
                        revoked_at: time(row, "revoked_at")?,
                    })
                })
                .collect())
        })
    }

    fn record_renewal(
        &self,
        id: &WireDaemonId,
        from: RenewedFrom<'_>,
        serial: &CertSerial,
        issued: u64,
        expires: u64,
    ) -> Result<(), StoreError> {
        let (from, returned_at) = match from {
            RenewedFrom::Link(from) => (from, None),
            RenewedFrom::Expired(from) => (from, Some(to_i64(issued))),
        };
        self.run(async {
            let mut tx = self.db.begin_write().await?;
            let done = sqlx::query(
                "UPDATE enrolled_daemons SET current_serial = $1, current_expires_at = $2, \
                 previous_serial = $3, returned_at = $4 \
                 WHERE tenant_id = $5 AND daemon_id = $6 AND revoked_at IS NULL \
                 AND ($7 = 0 OR current_serial = $8 OR previous_serial = $9)",
            )
            .bind(serial.as_str().to_owned())
            .bind(to_i64(expires))
            .bind(from.as_str().to_owned())
            .bind(returned_at)
            .bind(self.t())
            .bind(id.as_str().to_owned())
            .bind(i64::from(returned_at.is_some()))
            .bind(from.as_str().to_owned())
            .bind(from.as_str().to_owned())
            .execute(&mut *tx)
            .await?;
            if done.rows_affected() == 0 {
                return refuse("the daemon never enrolled, is revoked or has a newer certificate");
            }
            insert_serial(
                &mut tx,
                self.t(),
                id.as_str(),
                serial.as_str(),
                issued,
                expires,
            )
            .await?;
            tx.commit().await?;
            Ok(Ok(()))
        })
    }

    fn record_shown(&self, id: &WireDaemonId, serial: &CertSerial) -> Result<(), StoreError> {
        self.run(async {
            sqlx::query(
                "UPDATE enrolled_daemons SET previous_serial = NULL, returned_at = NULL \
                 WHERE tenant_id = $1 AND daemon_id = $2 AND current_serial = $3 \
                 AND previous_serial IS NOT NULL",
            )
            .bind(self.t())
            .bind(id.as_str().to_owned())
            .bind(serial.as_str().to_owned())
            .execute(self.db.pool())
            .await?;
            Ok(Ok(()))
        })
    }
}

async fn insert_serial(
    conn: &mut AnyConnection,
    tenant: String,
    daemon: &str,
    serial: &str,
    issued: u64,
    expires: u64,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "INSERT INTO cert_serials (tenant_id, serial, daemon_id, issued_at, expires_at) \
         VALUES ($1, $2, $3, $4, $5)",
    )
    .bind(tenant)
    .bind(serial.to_owned())
    .bind(daemon.to_owned())
    .bind(to_i64(issued))
    .bind(to_i64(expires))
    .execute(conn)
    .await
    .map(drop)
}

async fn insert_refresh(
    conn: &mut AnyConnection,
    tenant: String,
    token: &RefreshToken,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "INSERT INTO refresh_tokens \
         (tenant_id, token_hash, user_id, family, issued_at, expires_at, revoked_at) \
         VALUES ($1, $2, $3, $4, $5, $6, $7)",
    )
    .bind(tenant)
    .bind(token.hash.as_str().to_owned())
    .bind(token.user.as_str().to_owned())
    .bind(token.family.clone())
    .bind(to_i64(token.issued_at))
    .bind(to_i64(token.expires_at))
    .bind(token.revoked_at.map(to_i64))
    .execute(conn)
    .await
    .map(drop)
}
