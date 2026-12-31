//! The shared store suite (#1948, US1 scenario 3): the same cases on every backend, so the
//! implementations behave alike through `RegistryStore`, `AuthStore` and `AuditStore`. A backend
//! adds one `mod` below; a case ends with `reopen` where it proves state survives a restart.

use std::collections::BTreeSet;
use std::sync::Arc;

use micold_core::access::audit::NewAuditEntry;
use micold_core::access::auth::{
    Bootstrap, CertSerial, ClaimError, Identity, NewEnrollment, NewInvite, NewUser, Provider,
    RedeemError, RedeemRefusal, Redemption, RefreshToken, Role, TokenHash, UserId,
};
use micold_core::access::auth::{GuardError, ResetError, UnlinkError};
use micold_core::fleet::record::{DaemonRecord, Health, OwnerId, TenantId};
use micold_core::fleet::store::StoreError;
use micold_core::platform::daemon_config::Kind;
use micold_core::platform::protocol::routing::WireDaemonId;

use super::store_support::{
    Backend, FullBackend, JsonBackend, MemoryBackend, PostgresBackend, SqliteBackend,
};

pub(super) fn tenant(name: &str) -> TenantId {
    TenantId::new(Some(name))
}

pub(super) fn wire(id: &str) -> WireDaemonId {
    WireDaemonId::new(id).unwrap()
}

pub(super) fn daemon(tenant_name: &str, id: &str, name: &str) -> DaemonRecord {
    let mut record = DaemonRecord::new(
        wire(id),
        Kind::Kubernetes,
        name,
        81,
        BTreeSet::from(["git".to_owned()]),
        Some(tenant_name),
    );
    record.health = Health::Online;
    record.last_seen = 1_731_300_000;
    record
}

pub(super) fn keys(records: &[DaemonRecord]) -> Vec<(String, String)> {
    records
        .iter()
        .map(|r| (r.tenant.as_str().to_owned(), r.id.as_str().to_owned()))
        .collect()
}

pub(super) fn key(tenant_name: &str, id: &str) -> (String, String) {
    (tenant_name.to_owned(), id.to_owned())
}

// ---- registry cases ----

pub(super) fn upsert_inserts_then_updates(backend: &mut dyn Backend) {
    let store = backend.registry();
    store.upsert(&daemon("default", "a", "first")).unwrap();
    store.upsert(&daemon("default", "b", "other")).unwrap();
    let mut changed = daemon("default", "a", "second");
    changed.health = Health::Offline;
    store.upsert(&changed).unwrap();
    let loaded = store.load().unwrap();
    assert_eq!(loaded, vec![changed, daemon("default", "b", "other")]);
}

pub(super) fn remove_reports_whether_a_record_went(backend: &mut dyn Backend) {
    let store = backend.registry();
    store.upsert(&daemon("default", "a", "a")).unwrap();
    let default = tenant("default");
    assert!(!store.remove(&default, &wire("missing")).unwrap());
    assert!(!store.remove(&tenant("other"), &wire("a")).unwrap());
    assert!(store.remove(&default, &wire("a")).unwrap());
    assert!(!store.remove(&default, &wire("a")).unwrap());
    assert_eq!(store.load().unwrap(), Vec::new());
}

pub(super) fn save_replaces_the_whole_set_across_tenants(backend: &mut dyn Backend) {
    let store = backend.registry();
    store
        .save(&[daemon("acme", "a", "a"), daemon("default", "b", "b")])
        .unwrap();
    store
        .save(&[daemon("zeta", "c", "c"), daemon("acme", "a", "renamed")])
        .unwrap();
    assert_eq!(
        store.load().unwrap(),
        vec![daemon("acme", "a", "renamed"), daemon("zeta", "c", "c")],
        "the second save replaced the first, in every tenant, in one call"
    );
}

pub(super) fn load_is_ordered_by_tenant_then_id(backend: &mut dyn Backend) {
    let store = backend.registry();
    store
        .save(&[
            daemon("b", "x", "x"),
            daemon("a", "z", "z"),
            daemon("b", "a", "a"),
            daemon("a", "m", "m"),
        ])
        .unwrap();
    assert_eq!(
        keys(&store.load().unwrap()),
        vec![key("a", "m"), key("a", "z"), key("b", "a"), key("b", "x")]
    );
}

pub(super) fn tenant_records_survive_reopen(backend: &mut dyn Backend) {
    let store = backend.registry();
    store.upsert(&daemon("acme", "box", "acme box")).unwrap();
    store
        .upsert(&daemon("default", "box", "default box"))
        .unwrap();
    store.upsert(&daemon("acme", "solo", "solo")).unwrap();
    drop(store);
    backend.reopen();
    let loaded = backend.registry().load().unwrap();
    assert_eq!(
        loaded,
        vec![
            daemon("acme", "box", "acme box"),
            daemon("acme", "solo", "solo"),
            daemon("default", "box", "default box"),
        ],
        "a non-default tenant and the same id under two tenants are three records"
    );
}

pub(super) fn two_writers_upserting_different_ids_lose_neither(backend: &mut dyn Backend) {
    let store = backend.registry();
    let writers: Vec<_> = (0..2)
        .map(|writer| {
            let store = Arc::clone(&store);
            std::thread::spawn(move || {
                for n in 0..10 {
                    let id = format!("w{writer}-{n}");
                    store.upsert(&daemon("default", &id, &id)).unwrap();
                }
            })
        })
        .collect();
    for writer in writers {
        writer.join().unwrap();
    }
    assert_eq!(store.load().unwrap().len(), 20, "no upsert was lost");
}

/// `daemon(...)` owned by `user`.
fn owned(tenant_name: &str, id: &str, user: &str) -> DaemonRecord {
    let mut record = daemon(tenant_name, id, id);
    record.owner = OwnerId::parse(user);
    record
}

fn owners(records: &[DaemonRecord]) -> Vec<(String, String)> {
    records
        .iter()
        .map(|r| (r.id.as_str().to_owned(), r.owner.as_str().to_owned()))
        .collect()
}

pub(super) fn an_owner_survives_a_relink_upsert_and_a_whole_list_save(backend: &mut dyn Backend) {
    let store = backend.registry();
    store.upsert(&owned("default", "a", "alice")).unwrap();
    // A relink announces the daemon afresh, `unowned`.
    let mut relinked = daemon("default", "a", "renamed");
    store.upsert(&relinked).unwrap();
    let loaded = store.load().unwrap();
    assert_eq!(loaded[0].name, "renamed");
    assert_eq!(owners(&loaded), vec![("a".into(), "alice".into())]);
    relinked.name = "saved".into();
    store
        .save(&[relinked, daemon("default", "b", "b")])
        .unwrap();
    backend.reopen();
    let loaded = backend.registry().load().unwrap();
    assert_eq!(
        owners(&loaded),
        vec![("a".into(), "alice".into()), ("b".into(), "unowned".into())]
    );
    assert_eq!(loaded[0].name, "saved");
}

pub(super) fn an_owned_record_over_an_unowned_one_takes_its_owner(backend: &mut dyn Backend) {
    let store = backend.registry();
    store.upsert(&daemon("default", "a", "a")).unwrap();
    store.upsert(&owned("default", "a", "bob")).unwrap();
    store.save(&[daemon("default", "b", "b")]).unwrap();
    store
        .save(&[owned("default", "a", "carol"), owned("default", "b", "bob")])
        .unwrap();
    backend.reopen();
    let loaded = backend.registry().load().unwrap();
    assert_eq!(
        owners(&loaded),
        vec![("a".into(), "carol".into()), ("b".into(), "bob".into())]
    );
    let store = backend.registry();
    store.upsert(&owned("default", "a", "bob")).unwrap();
    assert_eq!(owners(&store.load().unwrap())[0].1, "bob");
}

pub(super) fn reassign_unowned_moves_the_tenants_unowned_records_once(backend: &mut dyn Backend) {
    let store = backend.registry();
    store
        .save(&[
            daemon("default", "a", "a"),
            daemon("default", "b", "b"),
            owned("default", "c", "carol"),
            daemon("other", "d", "d"),
        ])
        .unwrap();
    let default = tenant("default");
    assert_eq!(store.reassign_unowned(&default, &uid("owner")).unwrap(), 2);
    assert_eq!(store.reassign_unowned(&default, &uid("owner")).unwrap(), 0);
    backend.reopen();
    let loaded = backend.registry().load().unwrap();
    assert_eq!(
        owners(&loaded),
        vec![
            ("a".into(), "owner".into()),
            ("b".into(), "owner".into()),
            ("c".into(), "carol".into()),
            ("d".into(), "unowned".into()),
        ]
    );
}

macro_rules! registry_tests {
    (postgres: $make:expr) => {
        registry_tests!(@cases [cfg_attr(not(micold_postgres), ignore = "needs MICOLD_TEST_POSTGRES_URL")] $make);
    };
    ($make:expr) => {
        registry_tests!(@cases [cfg_attr(any(), ignore)] $make);
    };
    (@cases $attr:tt $make:expr) => {
        registry_tests!(@each $attr $make,
            upsert_inserts_then_updates,
            remove_reports_whether_a_record_went,
            save_replaces_the_whole_set_across_tenants,
            load_is_ordered_by_tenant_then_id,
            tenant_records_survive_reopen,
            two_writers_upserting_different_ids_lose_neither,
            an_owner_survives_a_relink_upsert_and_a_whole_list_save,
            an_owned_record_over_an_unowned_one_takes_its_owner,
            reassign_unowned_moves_the_tenants_unowned_records_once
        );
    };
    (@each $attr:tt $make:expr, $($case:ident),+) => {
        $(
            #[test]
            #$attr
            fn $case() {
                let Some(mut backend) = $make else { return };
                super::$case(&mut backend);
            }
        )+
    };
}

// ---- auth cases ----

pub(super) const T: u64 = 1_000;

pub(super) fn hash(token: &str) -> TokenHash {
    TokenHash::hash_of(token)
}

pub(super) fn uid(text: &str) -> UserId {
    UserId::new(text).unwrap()
}

pub(super) fn new_user(id: &str, role: Role) -> NewUser {
    NewUser {
        id: uid(id),
        display_name: format!("User {id}"),
        role,
        created_at: T,
    }
}

pub(super) fn refresh_token(
    token: &str,
    user: &str,
    family: &str,
    expires_at: u64,
) -> RefreshToken {
    RefreshToken {
        hash: hash(token),
        user: uid(user),
        family: family.to_owned(),
        issued_at: T,
        expires_at,
        revoked_at: None,
    }
}

pub(super) fn invite(id: &str, token: &str, expires_at: u64) -> NewInvite {
    NewInvite {
        id: id.to_owned(),
        token_hash: hash(token),
        role: Role::Operator,
        email: Some("ann@example.test".to_owned()),
        created_by: uid("owner"),
        created_at: T,
        expires_at,
    }
}

pub(super) fn refused<R: std::fmt::Debug>(result: Result<R, StoreError>) {
    assert!(
        matches!(result, Err(StoreError::Refused { .. })),
        "expected Refused, got {result:?}"
    );
}

pub(super) fn a_user_is_created_once_and_read_back(backend: &mut impl FullBackend) {
    let t = tenant("default");
    let auth = backend.auth(&t);
    let created = auth.create_user(&new_user("u1", Role::Viewer)).unwrap();
    assert_eq!(created.role, Role::Viewer);
    assert_eq!(created.removed_at, None);
    refused(auth.create_user(&new_user("u1", Role::Owner)));
    drop(auth);
    backend.reopen();
    let auth = backend.auth(&t);
    assert_eq!(auth.user(&uid("u1")).unwrap().unwrap().role, Role::Viewer);
    assert_eq!(auth.user(&uid("nobody")).unwrap(), None);
}

pub(super) fn a_role_is_set_only_on_a_known_user(backend: &mut impl FullBackend) {
    let t = tenant("default");
    let auth = backend.auth(&t);
    auth.create_user(&new_user("u1", Role::Viewer)).unwrap();
    auth.set_role(&uid("u1"), Role::Operator).unwrap();
    refused(auth.set_role(&uid("nobody"), Role::Owner));
    drop(auth);
    backend.reopen();
    let role = backend.auth(&t).user(&uid("u1")).unwrap().unwrap().role;
    assert_eq!(role, Role::Operator);
}

pub(super) fn a_removed_user_is_unlisted_but_kept(backend: &mut impl FullBackend) {
    let t = tenant("default");
    let auth = backend.auth(&t);
    auth.create_user(&new_user("u1", Role::Operator)).unwrap();
    auth.create_user(&new_user("u2", Role::Owner)).unwrap();
    auth.remove_user(&uid("u1"), T + 5).unwrap();
    refused(auth.remove_user(&uid("nobody"), T + 5));
    drop(auth);
    backend.reopen();
    let auth = backend.auth(&t);
    let listed: Vec<_> = auth.users().unwrap().into_iter().map(|u| u.id).collect();
    assert_eq!(listed, vec![uid("u2")], "a removed user is not listed");
    let removed = auth.user(&uid("u1")).unwrap().unwrap();
    assert_eq!(removed.removed_at, Some(T + 5));
    assert_eq!(removed.role, Role::Operator);
}

pub(super) fn removing_a_user_revokes_its_refresh_tokens_only(backend: &mut impl FullBackend) {
    let t = tenant("default");
    let auth = backend.auth(&t);
    auth.create_user(&new_user("u1", Role::Viewer)).unwrap();
    auth.create_user(&new_user("u2", Role::Owner)).unwrap();
    auth.put_refresh(&refresh_token("r1", "u1", "f1", T + 100))
        .unwrap();
    auth.put_refresh(&refresh_token("r2", "u1", "f2", T + 100))
        .unwrap();
    auth.put_refresh(&refresh_token("r3", "u2", "f3", T + 100))
        .unwrap();
    auth.remove_user(&uid("u1"), T + 5).unwrap();
    drop(auth);
    backend.reopen();
    let auth = backend.auth(&t);
    for token in ["r1", "r2"] {
        let stored = auth.refresh(&hash(token)).unwrap().unwrap();
        assert_eq!(
            stored.revoked_at,
            Some(T + 5),
            "{token} revoked with the user"
        );
    }
    assert_eq!(auth.refresh(&hash("r3")).unwrap().unwrap().revoked_at, None);
}

fn github(user: &str, email: &str) -> Identity {
    Identity {
        provider: Provider::GitHub,
        subject: "gh-42".to_owned(),
        user: uid(user),
        email: Some(email.to_owned()),
        email_verified: true,
    }
}

/// A tenant with users `u1` (owner) and `u2` (viewer), `gh-42` on GitHub linked to `u1`.
fn with_identity(backend: &mut impl FullBackend) -> TenantId {
    let t = tenant("default");
    let auth = backend.auth(&t);
    auth.create_user(&new_user("u1", Role::Owner)).unwrap();
    auth.create_user(&new_user("u2", Role::Viewer)).unwrap();
    auth.link_identity(&github("u1", "a@example.test")).unwrap();
    t
}

pub(super) fn an_identity_relinks_to_its_user_and_survives_reopen(backend: &mut impl FullBackend) {
    let t = with_identity(backend);
    backend
        .auth(&t)
        .link_identity(&github("u1", "b@example.test"))
        .unwrap();
    backend.reopen();
    let auth = backend.auth(&t);
    let found = auth.user_by_identity(Provider::GitHub, "gh-42").unwrap();
    assert_eq!(found.map(|u| u.id), Some(uid("u1")));
    assert_eq!(
        auth.user_by_identity(Provider::GitHub, "unknown").unwrap(),
        None
    );
}

pub(super) fn a_linked_identity_is_refused_for_another_user(backend: &mut impl FullBackend) {
    let t = with_identity(backend);
    let auth = backend.auth(&t);
    refused(auth.link_identity(&github("u2", "a@example.test")));
    let found = auth.user_by_identity(Provider::GitHub, "gh-42").unwrap();
    assert_eq!(found.map(|u| u.id), Some(uid("u1")));
}

pub(super) fn an_identity_for_an_unknown_user_is_refused(backend: &mut impl FullBackend) {
    let t = with_identity(backend);
    let auth = backend.auth(&t);
    refused(auth.link_identity(&Identity {
        subject: "gh-7".to_owned(),
        ..github("ghost", "x@example.test")
    }));
    assert_eq!(
        auth.user_by_identity(Provider::GitHub, "gh-7").unwrap(),
        None
    );
}

pub(super) fn an_identity_subject_is_scoped_by_provider(backend: &mut impl FullBackend) {
    let t = with_identity(backend);
    let auth = backend.auth(&t);
    let google = Identity {
        provider: Provider::Google,
        ..github("u2", "g@example.test")
    };
    auth.link_identity(&google).unwrap();
    let found = auth.user_by_identity(Provider::Google, "gh-42").unwrap();
    assert_eq!(
        found.map(|u| u.id),
        Some(uid("u2")),
        "same subject, other provider"
    );
}

pub(super) fn a_removed_users_identity_finds_nobody(backend: &mut impl FullBackend) {
    let t = with_identity(backend);
    let auth = backend.auth(&t);
    auth.remove_user(&uid("u1"), T).unwrap();
    assert_eq!(
        auth.user_by_identity(Provider::GitHub, "gh-42").unwrap(),
        None
    );
}

/// A tenant with users `u1`, `u2` and invites `i1` (`tok-1`, live) and `i2` (`tok-2`, expires at T+10).
fn with_invites(backend: &mut impl FullBackend) -> TenantId {
    let t = tenant("default");
    let auth = backend.auth(&t);
    auth.create_user(&new_user("u1", Role::Viewer)).unwrap();
    auth.create_user(&new_user("u2", Role::Viewer)).unwrap();
    auth.create_invite(&invite("i1", "tok-1", T + 100)).unwrap();
    auth.create_invite(&invite("i2", "tok-2", T + 10)).unwrap();
    t
}

pub(super) fn an_invite_id_or_token_is_refused_twice(backend: &mut impl FullBackend) {
    let t = with_invites(backend);
    let auth = backend.auth(&t);
    refused(auth.create_invite(&invite("i1", "tok-3", T + 100)));
    refused(auth.create_invite(&invite("i3", "tok-1", T + 100)));
}

pub(super) fn an_unknown_or_expired_invite_is_refused(backend: &mut impl FullBackend) {
    let t = with_invites(backend);
    let auth = backend.auth(&t);
    refused(auth.redeem_invite(&hash("unknown"), &uid("u1"), T + 1));
    refused(auth.redeem_invite(&hash("tok-2"), &uid("u1"), T + 10));
}

pub(super) fn an_invite_for_an_unknown_user_is_refused_and_stays_redeemable(
    backend: &mut impl FullBackend,
) {
    let t = with_invites(backend);
    let auth = backend.auth(&t);
    // M1 review B F2.
    refused(auth.redeem_invite(&hash("tok-1"), &uid("ghost"), T + 11));
    auth.redeem_invite(&hash("tok-1"), &uid("u1"), T + 20)
        .unwrap();
}

pub(super) fn an_invite_is_redeemed_once(backend: &mut impl FullBackend) {
    let t = with_invites(backend);
    let auth = backend.auth(&t);
    let redeemed = auth
        .redeem_invite(&hash("tok-1"), &uid("u1"), T + 20)
        .unwrap();
    assert_eq!(redeemed.id, "i1");
    assert_eq!(redeemed.role, Role::Operator);
    assert_eq!(redeemed.redeemed_by, Some(uid("u1")));
    assert_eq!(redeemed.redeemed_at, Some(T + 20));
    drop(auth);
    backend.reopen();
    let auth = backend.auth(&t);
    refused(auth.redeem_invite(&hash("tok-1"), &uid("u2"), T + 30));
}

pub(super) fn no_bootstrap_code_is_consumed_before_one_is_set(backend: &mut impl FullBackend) {
    let t = tenant("default");
    let auth = backend.auth(&t);
    assert_eq!(auth.bootstrap().unwrap(), None);
    refused(auth.consume_bootstrap(&hash("code"), T));
}

pub(super) fn only_the_latest_bootstrap_code_is_consumed(backend: &mut impl FullBackend) {
    let t = tenant("default");
    let auth = backend.auth(&t);
    auth.set_bootstrap(&hash("code"), T).unwrap();
    auth.set_bootstrap(&hash("code-2"), T + 1).unwrap();
    refused(auth.consume_bootstrap(&hash("code"), T + 2));
    auth.consume_bootstrap(&hash("code-2"), T + 3).unwrap();
}

pub(super) fn the_bootstrap_code_is_consumed_once_and_then_fixed(backend: &mut impl FullBackend) {
    let t = tenant("default");
    let auth = backend.auth(&t);
    auth.set_bootstrap(&hash("code-2"), T + 1).unwrap();
    auth.consume_bootstrap(&hash("code-2"), T + 3).unwrap();
    refused(auth.consume_bootstrap(&hash("code-2"), T + 4));
    refused(auth.set_bootstrap(&hash("code-3"), T + 5));
    drop(auth);
    backend.reopen();
    let stored = backend.auth(&t).bootstrap().unwrap();
    assert_eq!(
        stored,
        Some(Bootstrap {
            code_hash: hash("code-2"),
            created_at: T + 1,
            consumed_at: Some(T + 3),
        })
    );
}

/// A tenant with user `u1` and its refresh token `a` in family `fam`.
fn with_refresh_token(backend: &mut impl FullBackend) -> TenantId {
    let t = tenant("default");
    let auth = backend.auth(&t);
    auth.create_user(&new_user("u1", Role::Owner)).unwrap();
    auth.put_refresh(&refresh_token("a", "u1", "fam", T + 100))
        .unwrap();
    t
}

pub(super) fn a_refresh_token_is_refused_twice_and_for_an_unknown_user(
    backend: &mut impl FullBackend,
) {
    let t = with_refresh_token(backend);
    let auth = backend.auth(&t);
    refused(auth.put_refresh(&refresh_token("a", "u1", "fam", T + 100)));
    refused(auth.put_refresh(&refresh_token("z", "ghost", "fam", T + 100)));
}

pub(super) fn a_rotation_revokes_the_old_token_and_stores_the_new(backend: &mut impl FullBackend) {
    let t = with_refresh_token(backend);
    let auth = backend.auth(&t);
    refused(auth.rotate_refresh(
        &hash("unknown"),
        &refresh_token("b", "u1", "fam", T + 100),
        T,
    ));
    auth.rotate_refresh(&hash("a"), &refresh_token("b", "u1", "fam", T + 100), T + 1)
        .unwrap();
    assert_eq!(
        auth.refresh(&hash("a")).unwrap().unwrap().revoked_at,
        Some(T + 1)
    );
    assert_eq!(auth.refresh(&hash("b")).unwrap().unwrap().revoked_at, None);
}

pub(super) fn a_reused_refresh_token_revokes_its_family_and_no_other(
    backend: &mut impl FullBackend,
) {
    let t = with_refresh_token(backend);
    let auth = backend.auth(&t);
    auth.rotate_refresh(&hash("a"), &refresh_token("b", "u1", "fam", T + 100), T + 1)
        .unwrap();
    auth.put_refresh(&refresh_token("other", "u1", "fam-2", T + 100))
        .unwrap();
    // The revoked token comes back: refused, and the family it belongs to is revoked.
    refused(auth.rotate_refresh(&hash("a"), &refresh_token("c", "u1", "fam", T + 100), T + 2));
    assert_eq!(
        auth.refresh(&hash("b")).unwrap().unwrap().revoked_at,
        Some(T + 2)
    );
    assert_eq!(auth.refresh(&hash("c")).unwrap(), None);
    assert_eq!(
        auth.refresh(&hash("other")).unwrap().unwrap().revoked_at,
        None
    );
}

pub(super) fn a_family_is_revoked_alone(backend: &mut impl FullBackend) {
    let t = with_refresh_token(backend);
    let auth = backend.auth(&t);
    auth.put_refresh(&refresh_token("other", "u1", "fam-2", T + 100))
        .unwrap();
    assert_eq!(auth.revoke_family("fam", T + 1).unwrap(), 1);
    assert_eq!(auth.revoke_family("fam", T + 2).unwrap(), 0);
    assert_eq!(
        auth.refresh(&hash("a")).unwrap().unwrap().revoked_at,
        Some(T + 1)
    );
    assert_eq!(
        auth.refresh(&hash("other")).unwrap().unwrap().revoked_at,
        None
    );
}

pub(super) fn a_local_link_on_a_fresh_store_creates_the_local_owner_once(
    backend: &mut impl FullBackend,
) {
    let t = tenant("default");
    let auth = backend.auth(&t);
    auth.create_local_link(&hash("link"), T, T + 600).unwrap();
    refused(auth.create_local_link(&hash("link"), T, T + 600));
    let owner = auth
        .redeem_local_link(&hash("link"), T + 1, &new_user("local", Role::Viewer))
        .unwrap();
    assert_eq!(auth.user(&owner).unwrap().unwrap().role, Role::Owner);
    refused(auth.redeem_local_link(&hash("link"), T + 2, &new_user("again", Role::Viewer)));
    assert_eq!(auth.users().unwrap().len(), 1);
    drop(auth);
    backend.reopen();
    let auth = backend.auth(&t);
    refused(auth.redeem_local_link(&hash("link"), T + 3, &new_user("again", Role::Viewer)));
}

pub(super) fn a_local_link_with_an_owner_returns_the_earliest_owner_and_creates_nobody(
    backend: &mut impl FullBackend,
) {
    let t = tenant("default");
    let auth = backend.auth(&t);
    let mut late = new_user("late", Role::Owner);
    late.created_at = T + 20;
    let mut early = new_user("early", Role::Owner);
    early.created_at = T + 10;
    auth.create_user(&late).unwrap();
    auth.create_user(&early).unwrap();
    auth.create_local_link(&hash("link"), T, T + 600).unwrap();
    let owner = auth
        .redeem_local_link(&hash("link"), T + 1, &new_user("new", Role::Viewer))
        .unwrap();
    assert_eq!(owner, uid("early"));
    assert_eq!(auth.users().unwrap().len(), 2);
}

pub(super) fn an_expired_or_unknown_local_link_is_refused_and_creates_nobody(
    backend: &mut impl FullBackend,
) {
    let t = tenant("default");
    let auth = backend.auth(&t);
    auth.create_local_link(&hash("link"), T, T + 600).unwrap();
    refused(auth.redeem_local_link(&hash("link"), T + 600, &new_user("local", Role::Owner)));
    refused(auth.redeem_local_link(&hash("nope"), T + 1, &new_user("local", Role::Owner)));
    assert!(auth.users().unwrap().is_empty());
}

pub(super) fn an_expired_refresh_token_is_refused_and_stays_as_it_was(
    backend: &mut impl FullBackend,
) {
    let t = with_refresh_token(backend);
    let auth = backend.auth(&t);
    refused(auth.rotate_refresh(
        &hash("a"),
        &refresh_token("d", "u1", "fam", T + 300),
        T + 100,
    ));
    assert_eq!(auth.refresh(&hash("a")).unwrap().unwrap().revoked_at, None);
    assert_eq!(auth.refresh(&hash("d")).unwrap(), None);
}

pub(super) fn revoking_a_users_refresh_tokens_counts_live_ones_and_survives_reopen(
    backend: &mut impl FullBackend,
) {
    let t = with_refresh_token(backend);
    let auth = backend.auth(&t);
    assert_eq!(auth.revoke_refresh_for(&uid("u1"), T + 3).unwrap(), 1);
    assert_eq!(auth.revoke_refresh_for(&uid("u1"), T + 4).unwrap(), 0);
    drop(auth);
    backend.reopen();
    let after = backend.auth(&t).refresh(&hash("a")).unwrap().unwrap();
    assert_eq!(after.revoked_at, Some(T + 3));
}

fn serial(text: &str) -> CertSerial {
    CertSerial::new(text).unwrap()
}

pub(super) fn a_serial_is_recorded_once_and_unrevoked(backend: &mut impl FullBackend) {
    let t = tenant("default");
    let auth = backend.auth(&t);
    auth.record_serial(&serial("0a"), &wire("box"), T, T + 100)
        .unwrap();
    refused(auth.record_serial(&serial("0a"), &wire("box"), T, T + 100));
    assert!(!auth.is_revoked(&serial("0a")).unwrap());
}

pub(super) fn a_revocation_keeps_its_first_time_and_reason_across_reopen(
    backend: &mut impl FullBackend,
) {
    let t = tenant("default");
    let auth = backend.auth(&t);
    auth.record_serial(&serial("0a"), &wire("box"), T, T + 100)
        .unwrap();
    auth.revoke_serial(&serial("0a"), T + 2, "lost").unwrap();
    auth.revoke_serial(&serial("0a"), T + 9, "again").unwrap();
    auth.revoke_serial(&serial("0b"), T + 1, "stolen").unwrap();
    drop(auth);
    backend.reopen();
    let auth = backend.auth(&t);
    assert!(auth.is_revoked(&serial("0a")).unwrap());
    assert!(auth.is_revoked(&serial("0b")).unwrap());
    assert!(!auth.is_revoked(&serial("0c")).unwrap());
    let revoked = auth.revocations().unwrap();
    let listed: Vec<_> = revoked
        .iter()
        .map(|r| (r.serial.as_str(), r.revoked_at, r.reason.as_str()))
        .collect();
    assert_eq!(listed, vec![("0b", T + 1, "stolen"), ("0a", T + 2, "lost")]);
}

pub(super) fn enrollment(token: &str, expires_at: u64) -> NewEnrollment {
    NewEnrollment {
        token_hash: hash(token),
        token_id: format!("id-{token}"),
        label: None,
        bound_daemon_id: None,
        created_by: None,
        created_at: T,
        expires_at,
    }
}

/// A redemption of `daemon` with certificate serial `serial`, issued at `T`.
pub(super) fn redemption(daemon: &str, serial: &str) -> Redemption {
    Redemption {
        daemon: wire(daemon),
        serial: CertSerial::new(serial).unwrap(),
        issued_at: T,
        expires_at: T + 1_000,
    }
}

pub(super) fn an_enrollment_token_is_refused_twice(backend: &mut impl FullBackend) {
    let t = tenant("default");
    let auth = backend.auth(&t);
    auth.create_enrollment(&enrollment("e1", T + 50)).unwrap();
    refused(auth.create_enrollment(&enrollment("e1", T + 50)));
}

pub(super) fn an_unknown_or_expired_enrollment_is_refused(backend: &mut impl FullBackend) {
    let t = tenant("default");
    let auth = backend.auth(&t);
    auth.create_enrollment(&enrollment("e2", T + 5)).unwrap();
    let attempt = |token: &str, at: u64| {
        auth.redeem_enrollment_issuing(&hash(token), &redemption("box", "0a"), at)
    };
    assert_eq!(
        attempt("unknown", T + 1),
        Err(RedeemError::Refused(RedeemRefusal::Unknown))
    );
    assert_eq!(
        attempt("e2", T + 5),
        Err(RedeemError::Refused(RedeemRefusal::Expired))
    );
}

pub(super) fn an_enrollment_is_redeemed_once_across_reopen(backend: &mut impl FullBackend) {
    let t = tenant("default");
    let auth = backend.auth(&t);
    auth.create_enrollment(&enrollment("e1", T + 50)).unwrap();
    auth.redeem_enrollment_issuing(&hash("e1"), &redemption("box", "0a"), T + 6)
        .unwrap();
    drop(auth);
    backend.reopen();
    assert_eq!(
        backend
            .auth(&t)
            .redeem_enrollment_issuing(&hash("e1"), &redemption("box2", "0b"), T + 7),
        Err(RedeemError::Refused(RedeemRefusal::Spent))
    );
}

pub(super) fn two_tenants_on_one_backend_see_disjoint_rows(backend: &mut impl FullBackend) {
    let (a, b) = (tenant("acme"), tenant("beta"));
    let (auth_a, auth_b) = (backend.auth(&a), backend.auth(&b));
    auth_a.create_user(&new_user("u1", Role::Owner)).unwrap();
    auth_b.create_user(&new_user("u1", Role::Viewer)).unwrap();
    auth_b.create_user(&new_user("u2", Role::Viewer)).unwrap();
    auth_a.create_invite(&invite("i1", "tok", T + 100)).unwrap();
    auth_a.set_bootstrap(&hash("code"), T).unwrap();
    auth_a
        .revoke_serial(&CertSerial::new("0a").unwrap(), T, "x")
        .unwrap();
    drop((auth_a, auth_b));
    backend.reopen();

    let (auth_a, auth_b) = (backend.auth(&a), backend.auth(&b));
    assert_eq!(auth_a.users().unwrap().len(), 1);
    assert_eq!(auth_b.users().unwrap().len(), 2);
    assert_eq!(auth_a.user(&uid("u1")).unwrap().unwrap().role, Role::Owner);
    assert_eq!(auth_b.user(&uid("u1")).unwrap().unwrap().role, Role::Viewer);
    refused(auth_b.redeem_invite(&hash("tok"), &uid("u1"), T + 1));
    assert_eq!(auth_b.bootstrap().unwrap(), None);
    assert!(auth_b.revocations().unwrap().is_empty());
    assert!(!auth_b.is_revoked(&CertSerial::new("0a").unwrap()).unwrap());
    auth_a
        .redeem_invite(&hash("tok"), &uid("u1"), T + 1)
        .unwrap();
}

fn linked(provider: Provider, subject: &str, user: &str) -> Identity {
    Identity {
        provider,
        subject: subject.to_owned(),
        user: uid(user),
        email: Some("ann@example.test".to_owned()),
        email_verified: true,
    }
}

pub(super) fn an_invite_creates_its_user_and_identity_once_with_the_invites_role(
    backend: &mut impl FullBackend,
) {
    let t = tenant("default");
    let auth = backend.auth(&t);
    auth.create_invite(&invite("i1", "tok", T + 100)).unwrap();
    assert!(auth
        .invite_by_hash(&hash("tok"))
        .unwrap()
        .unwrap()
        .redeemed_at
        .is_none());
    assert_eq!(auth.invite_by_hash(&hash("nope")).unwrap(), None);
    let redeemed = auth
        .redeem_invite_creating(
            &hash("tok"),
            &new_user("u1", Role::Owner),
            &linked(Provider::GitHub, "7", "u1"),
            T + 1,
        )
        .unwrap();
    assert_eq!(redeemed.redeemed_by, Some(uid("u1")));
    assert_eq!(auth.user(&uid("u1")).unwrap().unwrap().role, Role::Operator);
    assert_eq!(
        auth.user_by_identity(Provider::GitHub, "7")
            .unwrap()
            .unwrap()
            .id,
        uid("u1")
    );
    assert_eq!(
        auth.redeem_invite_creating(
            &hash("tok"),
            &new_user("u2", Role::Viewer),
            &linked(Provider::GitHub, "8", "u2"),
            T + 2,
        ),
        Err(ClaimError::AlreadyRedeemed)
    );
    assert_eq!(auth.user(&uid("u2")).unwrap(), None);
    // An identity linked already loses, and the invite stays pending.
    auth.create_invite(&invite("i2", "tok-2", T + 100)).unwrap();
    assert_eq!(
        auth.redeem_invite_creating(
            &hash("tok-2"),
            &new_user("u3", Role::Viewer),
            &linked(Provider::GitHub, "7", "u3"),
            T + 3,
        ),
        Err(ClaimError::AlreadyRedeemed)
    );
    assert_eq!(auth.user(&uid("u3")).unwrap(), None);
    assert!(auth
        .invite_by_hash(&hash("tok-2"))
        .unwrap()
        .unwrap()
        .redeemed_at
        .is_none());
    // Expired.
    assert_eq!(
        auth.redeem_invite_creating(
            &hash("tok-2"),
            &new_user("u4", Role::Viewer),
            &linked(Provider::GitHub, "9", "u4"),
            T + 100,
        ),
        Err(ClaimError::AlreadyRedeemed)
    );
    assert_eq!(auth.users().unwrap().len(), 1);
}

pub(super) fn a_removed_users_identity_moves_to_the_user_a_new_invite_creates(
    backend: &mut impl FullBackend,
) {
    let t = tenant("default");
    let auth = backend.auth(&t);
    auth.create_invite(&invite("i1", "tok", T + 100)).unwrap();
    auth.redeem_invite_creating(
        &hash("tok"),
        &new_user("u1", Role::Viewer),
        &linked(Provider::GitHub, "7", "u1"),
        T + 1,
    )
    .unwrap();
    auth.remove_user(&uid("u1"), T + 2).unwrap();
    auth.create_invite(&invite("i2", "tok-2", T + 100)).unwrap();
    auth.redeem_invite_creating(
        &hash("tok-2"),
        &new_user("u2", Role::Viewer),
        &linked(Provider::GitHub, "7", "u2"),
        T + 3,
    )
    .unwrap();
    assert_eq!(
        auth.user_by_identity(Provider::GitHub, "7")
            .unwrap()
            .unwrap()
            .id,
        uid("u2")
    );
}

pub(super) fn the_bootstrap_code_creates_the_owner_once_while_none_exists(
    backend: &mut impl FullBackend,
) {
    let t = tenant("default");
    let auth = backend.auth(&t);
    auth.set_bootstrap(&hash("code"), T).unwrap();
    let use_it = |user: &str, subject: &str, at: u64, set_after: u64| {
        auth.consume_bootstrap_creating_owner(
            &hash("code"),
            &new_user(user, Role::Viewer),
            &linked(Provider::Google, subject, user),
            at,
            set_after,
        )
    };
    // Expired: set at T, valid only when set after `set_after`.
    assert_eq!(
        use_it("o0", "g0", T + 5, T),
        Err(ClaimError::AlreadyRedeemed)
    );
    assert_eq!(use_it("o1", "g1", T + 5, T - 1), Ok(()));
    assert_eq!(auth.user(&uid("o1")).unwrap().unwrap().role, Role::Owner);
    assert_eq!(
        use_it("o2", "g2", T + 6, T - 1),
        Err(ClaimError::AlreadyRedeemed)
    );
    assert_eq!(auth.users().unwrap().len(), 1);
}

pub(super) fn the_bootstrap_code_is_refused_while_an_owner_exists(backend: &mut impl FullBackend) {
    let t = tenant("default");
    let auth = backend.auth(&t);
    auth.create_user(&new_user("boss", Role::Owner)).unwrap();
    auth.set_bootstrap(&hash("code"), T).unwrap();
    assert_eq!(
        auth.consume_bootstrap_creating_owner(
            &hash("code"),
            &new_user("o1", Role::Owner),
            &linked(Provider::GitHub, "1", "o1"),
            T + 1,
            0,
        ),
        Err(ClaimError::AlreadyRedeemed)
    );
    assert_eq!(auth.bootstrap().unwrap().unwrap().consumed_at, None);
    assert_eq!(auth.users().unwrap().len(), 1);
}

pub(super) fn the_last_owner_is_never_demoted_or_removed_and_a_removal_revokes_refresh(
    backend: &mut impl FullBackend,
) {
    let t = tenant("default");
    let auth = backend.auth(&t);
    auth.create_user(&new_user("o1", Role::Owner)).unwrap();
    auth.create_user(&new_user("v1", Role::Viewer)).unwrap();
    assert_eq!(auth.owners().unwrap(), 1);
    assert_eq!(
        auth.set_role_keeping_owner(&uid("o1"), Role::Viewer),
        Err(GuardError::LastOwner)
    );
    assert_eq!(
        auth.remove_user_keeping_owner(&uid("o1"), T),
        Err(GuardError::LastOwner)
    );
    assert_eq!(
        auth.set_role_keeping_owner(&uid("nobody"), Role::Viewer),
        Err(GuardError::Unknown)
    );
    // Owner to owner is no demotion.
    auth.set_role_keeping_owner(&uid("o1"), Role::Owner)
        .unwrap();
    auth.set_role_keeping_owner(&uid("v1"), Role::Owner)
        .unwrap();
    assert_eq!(auth.owners().unwrap(), 2);
    auth.set_role_keeping_owner(&uid("o1"), Role::Operator)
        .unwrap();
    assert_eq!(auth.user(&uid("o1")).unwrap().unwrap().role, Role::Operator);
    assert_eq!(
        auth.remove_user_keeping_owner(&uid("v1"), T),
        Err(GuardError::LastOwner)
    );
    auth.put_refresh(&refresh_token("r", "o1", "fam", T + 500))
        .unwrap();
    auth.remove_user_keeping_owner(&uid("o1"), T + 1).unwrap();
    assert_eq!(
        auth.refresh(&hash("r")).unwrap().unwrap().revoked_at,
        Some(T + 1)
    );
    assert_eq!(
        auth.remove_user_keeping_owner(&uid("o1"), T + 2),
        Err(GuardError::Unknown),
        "a removed user is unknown"
    );
    assert_eq!(auth.owners().unwrap(), 1);
}

pub(super) fn two_owners_demoting_each_other_at_once_leave_one(backend: &mut impl FullBackend) {
    let t = tenant("default");
    let auth = backend.auth(&t);
    for round in 0..20 {
        let (a, b) = (format!("a{round}"), format!("b{round}"));
        auth.create_user(&new_user(&a, Role::Owner)).unwrap();
        auth.create_user(&new_user(&b, Role::Owner)).unwrap();
        // Everyone else steps aside first, so these two are the only owners.
        for user in auth.users().unwrap() {
            if user.role == Role::Owner && user.id != uid(&a) && user.id != uid(&b) {
                auth.set_role_keeping_owner(&user.id, Role::Viewer).unwrap();
            }
        }
        let results: Vec<_> = [a, b]
            .into_iter()
            .map(|target| {
                let auth = Arc::clone(&auth);
                std::thread::spawn(move || auth.set_role_keeping_owner(&uid(&target), Role::Viewer))
            })
            .collect::<Vec<_>>()
            .into_iter()
            .map(|handle| handle.join().unwrap())
            .collect();
        assert_eq!(auth.owners().unwrap(), 1, "round {round}: {results:?}");
        assert!(results.iter().any(Result::is_ok), "round {round}");
    }
}

pub(super) fn a_users_last_identity_is_never_unlinked(backend: &mut impl FullBackend) {
    let t = tenant("default");
    let auth = backend.auth(&t);
    auth.create_user(&new_user("u1", Role::Owner)).unwrap();
    auth.link_identity(&linked(Provider::GitHub, "1", "u1"))
        .unwrap();
    assert_eq!(
        auth.unlink_identity(Provider::GitHub, "1", &uid("u1")),
        Err(UnlinkError::LastIdentity)
    );
    assert!(auth
        .user_by_identity(Provider::GitHub, "1")
        .unwrap()
        .is_some());
    auth.link_identity(&linked(Provider::Google, "g", "u1"))
        .unwrap();
    assert_eq!(
        auth.unlink_identity(Provider::GitHub, "1", &uid("other")),
        Err(UnlinkError::Unknown)
    );
    auth.unlink_identity(Provider::GitHub, "1", &uid("u1"))
        .unwrap();
    assert!(auth
        .user_by_identity(Provider::GitHub, "1")
        .unwrap()
        .is_none());
    assert_eq!(
        auth.unlink_identity(Provider::Google, "g", &uid("u1")),
        Err(UnlinkError::LastIdentity)
    );
    assert_eq!(
        auth.unlink_identity(Provider::GitHub, "1", &uid("u1")),
        Err(UnlinkError::Unknown)
    );
}

pub(super) fn identities_list_active_users_only(backend: &mut impl FullBackend) {
    let t = tenant("default");
    let auth = backend.auth(&t);
    auth.create_user(&new_user("u1", Role::Owner)).unwrap();
    auth.create_user(&new_user("u2", Role::Viewer)).unwrap();
    auth.link_identity(&linked(Provider::GitHub, "1", "u1"))
        .unwrap();
    auth.link_identity(&linked(Provider::Google, "g", "u1"))
        .unwrap();
    auth.link_identity(&linked(Provider::GitHub, "2", "u2"))
        .unwrap();
    let keys = |auth: &dyn micold_core::access::auth::AuthStore| -> Vec<(String, String)> {
        auth.identities()
            .unwrap()
            .into_iter()
            .map(|i| (i.user.as_str().to_owned(), i.subject))
            .collect()
    };
    let pair = |u: &str, s: &str| (u.to_owned(), s.to_owned());
    assert_eq!(
        keys(auth.as_ref()),
        [pair("u1", "1"), pair("u1", "g"), pair("u2", "2")]
    );
    auth.remove_user(&uid("u2"), 9).unwrap();
    assert_eq!(keys(auth.as_ref()), [pair("u1", "1"), pair("u1", "g")]);
}

pub(super) fn the_bootstrap_reset_replaces_any_code_while_no_owner_exists(
    backend: &mut impl FullBackend,
) {
    let t = tenant("default");
    let auth = backend.auth(&t);
    auth.set_bootstrap(&hash("a"), T).unwrap();
    auth.reset_bootstrap(&hash("b"), T + 1).unwrap();
    assert_eq!(auth.bootstrap().unwrap().unwrap().code_hash, hash("b"));
    auth.consume_bootstrap(&hash("b"), T + 2).unwrap();
    // Consumed: `set_bootstrap` refuses, the reset replaces it and arms it again.
    refused(auth.set_bootstrap(&hash("c"), T + 3));
    auth.reset_bootstrap(&hash("c"), T + 3).unwrap();
    let armed = auth.bootstrap().unwrap().unwrap();
    assert_eq!((armed.code_hash, armed.consumed_at), (hash("c"), None));
    auth.reset_bootstrap(&hash("d"), T + 100_000).unwrap();
    auth.create_user(&new_user("boss", Role::Owner)).unwrap();
    assert_eq!(
        auth.reset_bootstrap(&hash("e"), T + 4),
        Err(ResetError::OwnerExists)
    );
    assert_eq!(auth.bootstrap().unwrap().unwrap().code_hash, hash("d"));
}

macro_rules! auth_tests {
    (postgres: $make:expr) => {
        auth_tests!(@cases [cfg_attr(not(micold_postgres), ignore = "needs MICOLD_TEST_POSTGRES_URL")] $make);
    };
    ($make:expr) => {
        auth_tests!(@cases [cfg_attr(any(), ignore)] $make);
    };
    (@cases $attr:tt $make:expr) => {
        auth_tests!(@each $attr $make,
            a_user_is_created_once_and_read_back,
            a_role_is_set_only_on_a_known_user,
            a_removed_user_is_unlisted_but_kept,
            removing_a_user_revokes_its_refresh_tokens_only,
            an_identity_relinks_to_its_user_and_survives_reopen,
            a_linked_identity_is_refused_for_another_user,
            an_identity_for_an_unknown_user_is_refused,
            an_identity_subject_is_scoped_by_provider,
            a_removed_users_identity_finds_nobody,
            an_invite_id_or_token_is_refused_twice,
            an_unknown_or_expired_invite_is_refused,
            an_invite_for_an_unknown_user_is_refused_and_stays_redeemable,
            an_invite_is_redeemed_once,
            no_bootstrap_code_is_consumed_before_one_is_set,
            only_the_latest_bootstrap_code_is_consumed,
            the_bootstrap_code_is_consumed_once_and_then_fixed,
            a_refresh_token_is_refused_twice_and_for_an_unknown_user,
            a_rotation_revokes_the_old_token_and_stores_the_new,
            a_reused_refresh_token_revokes_its_family_and_no_other,
            a_family_is_revoked_alone,
            a_local_link_on_a_fresh_store_creates_the_local_owner_once,
            a_local_link_with_an_owner_returns_the_earliest_owner_and_creates_nobody,
            an_expired_or_unknown_local_link_is_refused_and_creates_nobody,
            an_expired_refresh_token_is_refused_and_stays_as_it_was,
            revoking_a_users_refresh_tokens_counts_live_ones_and_survives_reopen,
            a_serial_is_recorded_once_and_unrevoked,
            a_revocation_keeps_its_first_time_and_reason_across_reopen,
            an_enrollment_token_is_refused_twice,
            an_unknown_or_expired_enrollment_is_refused,
            an_enrollment_is_redeemed_once_across_reopen,
            two_tenants_on_one_backend_see_disjoint_rows,
            an_invite_creates_its_user_and_identity_once_with_the_invites_role,
            a_removed_users_identity_moves_to_the_user_a_new_invite_creates,
            the_bootstrap_code_creates_the_owner_once_while_none_exists,
            the_bootstrap_code_is_refused_while_an_owner_exists,
            the_last_owner_is_never_demoted_or_removed_and_a_removal_revokes_refresh,
            two_owners_demoting_each_other_at_once_leave_one,
            a_users_last_identity_is_never_unlinked,
            identities_list_active_users_only,
            the_bootstrap_reset_replaces_any_code_while_no_owner_exists
        );
    };
    (@each $attr:tt $make:expr, $($case:ident),+) => {
        $(
            #[test]
            #$attr
            fn $case() {
                let Some(mut backend) = $make else { return };
                super::$case(&mut backend);
            }
        )+
    };
}

// ---- audit cases ----

pub(super) fn entry(at: u64, actor: &str, action: &str) -> NewAuditEntry {
    NewAuditEntry::new(at, actor, action, "target", "detail").unwrap()
}

pub(super) fn append_returns_a_strictly_increasing_seq(backend: &mut impl FullBackend) {
    let audit = backend.audit(&tenant("default"));
    let first = audit.append(&entry(T, "u1", "user.invite")).unwrap();
    let second = audit.append(&entry(T + 1, "u1", "user.remove")).unwrap();
    assert!(second.seq > first.seq, "{} then {}", first.seq, second.seq);
    assert_eq!(
        (first.at, first.actor.as_str(), first.action.as_str()),
        (T, "u1", "user.invite")
    );
    assert_eq!(
        (first.target.as_str(), first.detail.as_str()),
        ("target", "detail")
    );
}

pub(super) fn recent_is_newest_first_by_keyset(backend: &mut impl FullBackend) {
    let audit = backend.audit(&tenant("default"));
    let seqs: Vec<i64> = (0..5)
        .map(|n| audit.append(&entry(T + n, "u1", "x.y")).unwrap().seq)
        .collect();
    let page = audit.recent(2, None).unwrap();
    assert_eq!(
        page.iter().map(|e| e.seq).collect::<Vec<_>>(),
        vec![seqs[4], seqs[3]]
    );
    let next = audit.recent(2, Some(seqs[3])).unwrap();
    assert_eq!(
        next.iter().map(|e| e.seq).collect::<Vec<_>>(),
        vec![seqs[2], seqs[1]]
    );
    let last = audit.recent(10, Some(seqs[1])).unwrap();
    assert_eq!(
        last.iter().map(|e| e.seq).collect::<Vec<_>>(),
        vec![seqs[0]]
    );
    assert!(audit.recent(0, None).unwrap().is_empty());
}

pub(super) fn by_actor_filters_and_orders_newest_first(backend: &mut impl FullBackend) {
    let audit = backend.audit(&tenant("default"));
    for (n, actor) in ["u1", "u2", "u1", "u1"].into_iter().enumerate() {
        audit.append(&entry(T + n as u64, actor, "x.y")).unwrap();
    }
    let found = audit.by_actor("u1", 2).unwrap();
    let ats: Vec<u64> = found.iter().map(|e| e.at).collect();
    assert_eq!(ats, vec![T + 3, T + 2]);
    assert_eq!(audit.by_actor("u1", 10).unwrap().len(), 3);
    assert!(audit.by_actor("nobody", 10).unwrap().is_empty());
}

pub(super) fn audit_entries_are_per_tenant_and_survive_reopen(backend: &mut impl FullBackend) {
    let (a, b) = (tenant("acme"), tenant("beta"));
    let (audit_a, audit_b) = (backend.audit(&a), backend.audit(&b));
    let in_a = audit_a.append(&entry(T, "u1", "a.one")).unwrap();
    let in_b = audit_b.append(&entry(T + 1, "u1", "b.one")).unwrap();
    assert_ne!(in_a.seq, in_b.seq, "one sequence for the database");
    drop((audit_a, audit_b));
    backend.reopen();

    let (audit_a, audit_b) = (backend.audit(&a), backend.audit(&b));
    assert_eq!(audit_a.recent(10, None).unwrap(), vec![in_a]);
    assert_eq!(audit_b.recent(10, None).unwrap(), vec![in_b]);
    assert_eq!(audit_a.by_actor("u1", 10).unwrap().len(), 1);
    let later = audit_a.append(&entry(T + 2, "u1", "a.two")).unwrap();
    assert!(later.seq > audit_b.recent(1, None).unwrap()[0].seq);
}

macro_rules! audit_tests {
    (postgres: $make:expr) => {
        audit_tests!(@cases [cfg_attr(not(micold_postgres), ignore = "needs MICOLD_TEST_POSTGRES_URL")] $make);
    };
    ($make:expr) => {
        audit_tests!(@cases [cfg_attr(any(), ignore)] $make);
    };
    (@cases $attr:tt $make:expr) => {
        audit_tests!(@each $attr $make,
            append_returns_a_strictly_increasing_seq,
            recent_is_newest_first_by_keyset,
            by_actor_filters_and_orders_newest_first,
            audit_entries_are_per_tenant_and_survive_reopen
        );
    };
    (@each $attr:tt $make:expr, $($case:ident),+) => {
        $(
            #[test]
            #$attr
            fn $case() {
                let Some(mut backend) = $make else { return };
                super::$case(&mut backend);
            }
        )+
    };
}

mod memory {
    registry_tests!(Some(super::MemoryBackend::new()));
    auth_tests!(Some(super::MemoryBackend::new()));
    audit_tests!(Some(super::MemoryBackend::new()));
}

mod json {
    registry_tests!(Some(super::JsonBackend::new()));
}

mod sqlite {
    registry_tests!(Some(super::SqliteBackend::new()));
    auth_tests!(Some(super::SqliteBackend::new()));
    audit_tests!(Some(super::SqliteBackend::new()));
}

mod postgres {
    registry_tests!(postgres: super::PostgresBackend::new());
    auth_tests!(postgres: super::PostgresBackend::new());
    audit_tests!(postgres: super::PostgresBackend::new());
}

// ---- the marks on a coordinator's messages (#3230) ----

mod message_marks {
    use std::sync::Arc;

    use micold_core::coordination::message::{
        Insert, MessageKind, MessageState, MessageStore, NewMessage, StatePatch,
    };
    use micold_core::fleet::record::TenantId;
    use micold_orchestrator::coordination::messages_store::SqlMessageStore;
    use micold_orchestrator::platform::store::StoreHandle;

    use crate::store_support::dialect_handles;

    fn store(handle: &Arc<StoreHandle>) -> SqlMessageStore {
        SqlMessageStore::new(handle.clone(), TenantId::default())
    }

    /// Store one event for coordinator `c1`; its id.
    fn event(store: &SqlMessageStore, request: &str) -> String {
        let new = NewMessage {
            coordinator: "c1".into(),
            kind: MessageKind::Event,
            from_session: "daemon".into(),
            to_session: None,
            unit: None,
            request_id: request.into(),
            reply_to: None,
            subject: "s".into(),
            body: "b".into(),
            options: vec![],
            outcome: None,
            prs: vec![],
            event_type: Some("stuck".into()),
        };
        let Insert::New(m) = store.insert(new, 1).unwrap() else {
            panic!("{request}: not stored")
        };
        m.id
    }

    /// `listed_at` and `withdrawn_at` of each message of `c1`, oldest first.
    fn times(store: &SqlMessageStore) -> Vec<(Option<i64>, Option<i64>)> {
        let rows = store.list("c1").unwrap();
        rows.iter()
            .map(|(_, s): &(_, MessageState)| (s.listed_at, s.withdrawn_at))
            .collect()
    }

    fn at(listed: i64, withdrawn: i64) -> StatePatch {
        StatePatch {
            listed_at: Some(listed),
            withdrawn_at: Some(withdrawn),
            ..Default::default()
        }
    }

    #[test]
    fn the_last_listing_and_the_first_withdrawal_are_kept() {
        for (dialect, handle, _keep) in dialect_handles() {
            let s = store(&handle);
            let id = event(&s, "r1");
            assert_eq!(times(&s), [(None, None)], "{dialect}");
            assert!(s.patch(&id, &at(5, 6)).unwrap(), "{dialect}");
            assert!(s.patch(&id, &at(8, 9)).unwrap(), "{dialect}");
            assert_eq!(times(&s), [(Some(8), Some(6))], "{dialect}");
            // A patch that names neither leaves both.
            s.patch(&id, &StatePatch::default()).unwrap();
            assert_eq!(times(&s), [(Some(8), Some(6))], "{dialect}");
        }
    }

    #[test]
    fn a_mark_applies_to_every_message_named_and_passes_over_an_unknown_one() {
        for (dialect, handle, _keep) in dialect_handles() {
            let s = store(&handle);
            let ids = [event(&s, "r1"), "missing".to_owned(), event(&s, "r2")];
            event(&s, "r3");
            s.mark(&ids, &at(5, 6)).unwrap();
            s.mark(&ids, &at(8, 9)).unwrap();
            assert_eq!(
                times(&s),
                [(Some(8), Some(6)), (Some(8), Some(6)), (None, None)],
                "{dialect}"
            );
        }
    }

    #[test]
    fn a_mark_that_cannot_be_stored_for_one_message_is_stored_for_none() {
        for (dialect, handle, _keep) in dialect_handles() {
            let s = store(&handle);
            let ids = [event(&s, "r1"), event(&s, "r2"), event(&s, "r3")];
            let refused = &ids[1];
            // The store itself refuses to list the second one.
            let refuse = if dialect == "postgres" {
                format!(
                    "ALTER TABLE message_state ADD CONSTRAINT refuse_one \
                     CHECK (message_id <> '{refused}' OR listed_at IS NULL)"
                )
            } else {
                format!(
                    "CREATE TRIGGER refuse_one BEFORE UPDATE ON message_state \
                     WHEN NEW.message_id = '{refused}' \
                     BEGIN SELECT RAISE(ABORT, 'refused'); END"
                )
            };
            handle
                .block_on(async { sqlx::query(&refuse).execute(handle.pool()).await })
                .unwrap()
                .unwrap();
            assert!(s.mark(&ids, &at(5, 6)).is_err(), "{dialect}");
            assert_eq!(times(&s), [(None, None); 3], "{dialect}");
        }
    }
}

// ---- the offers of room that still count (#3230) ----

mod capacity_offers {
    use micold_core::coordination::board::Phase;
    use micold_core::coordination::message::{
        Insert, MessageKind, MessageStore, NewMessage, StatePatch,
    };
    use micold_core::coordination::queue::{Judged, OfferRow};
    use micold_core::fleet::record::TenantId;
    use micold_orchestrator::coordination::capacity_offers_store::SqlOfferStore;
    use micold_orchestrator::coordination::messages_store::SqlMessageStore;

    use crate::store_support::dialect_handles;

    fn offer(messages: &SqlMessageStore, coordinator: &str, request: &str) -> String {
        let new = NewMessage {
            coordinator: coordinator.into(),
            kind: MessageKind::Event,
            from_session: "daemon".into(),
            to_session: None,
            unit: None,
            request_id: request.into(),
            reply_to: None,
            subject: "s".into(),
            body: "b".into(),
            options: vec![],
            outcome: None,
            prs: vec![],
            event_type: Some("capacity_free".into()),
        };
        let Insert::New(m) = messages.insert(new, 1).unwrap() else {
            panic!("{request}: not stored")
        };
        m.id
    }

    fn row(message: &str, coordinator: &str, task: &str) -> OfferRow {
        OfferRow {
            message: message.into(),
            coordinator: coordinator.into(),
            task: task.into(),
            phase: Phase::Plan,
            held: true,
            acked: false,
            withdrawn: false,
        }
    }

    #[test]
    fn rows_are_written_changed_and_go_with_what_a_look_found() {
        for (dialect, handle, _keep) in dialect_handles() {
            let messages = SqlMessageStore::new(handle.clone(), TenantId::default());
            let offers = SqlOfferStore::new(handle.clone(), TenantId::default());
            let first = offer(&messages, "c1", "r1");
            let second = offer(&messages, "c1", "r2");
            let other = offer(&messages, "c2", "r3");
            let tasks = ["t1".to_owned(), "t2".to_owned()].map(|t| (t, Phase::Plan));
            offers.add(&first, "c1", &tasks).unwrap();
            offers.add(&second, "c1", &tasks[..1]).unwrap();
            offers.add(&other, "c2", &tasks[..1]).unwrap();
            let read = |offers: &SqlOfferStore| {
                let mut rows = offers.rows().unwrap();
                rows.sort_by(|a, b| (&a.coordinator, &a.task).cmp(&(&b.coordinator, &b.task)));
                rows
            };
            assert_eq!(read(&offers).len(), 4, "{dialect}");

            // One acknowledged: its `held` stays, and it is not withdrawn any more.
            let acked = StatePatch {
                acked_at: Some(2),
                ..Default::default()
            };
            messages.patch(&second, &acked).unwrap();
            let judged = Judged {
                spent: vec![(first.clone(), "t2".into())],
                held: vec![(first.clone(), false), (second.clone(), false)],
                withdrawn: vec![],
            };
            offers.apply(&judged, 3).unwrap();
            let mut kept = read(&offers);
            kept.retain(|r| r.coordinator == "c1");
            kept.sort_by_key(|r| r.held);
            let expected = [
                OfferRow {
                    held: false,
                    ..row(&first, "c1", "t1")
                },
                OfferRow {
                    acked: true,
                    ..row(&second, "c1", "t1")
                },
            ];
            assert_eq!(kept, expected, "{dialect}");

            let judged = Judged {
                withdrawn: vec![first.clone(), second.clone()],
                ..Judged::default()
            };
            offers.apply(&judged, 4).unwrap();
            let left: Vec<String> = read(&offers).into_iter().map(|r| r.message).collect();
            assert_eq!(left, [second.clone(), other.clone()], "{dialect}");
            let listed = messages.list("c1").unwrap();
            let withdrawn: Vec<Option<i64>> = listed.iter().map(|(_, s)| s.withdrawn_at).collect();
            assert_eq!(withdrawn, [Some(4), None], "{dialect}");

            offers.remove_coordinator("c1").unwrap();
            assert_eq!(read(&offers), [row(&other, "c2", "t1")], "{dialect}");
        }
    }
}

// ---- the orchestrator on a SQL store ----

/// `run_with` on a SQL store: `serve`'s load runs off the runtime, and a restart restores.
#[tokio::test(flavor = "multi_thread")]
async fn run_with_sql_store_starts_and_restores() {
    use crate::support::{announcement, record_when, FakeDaemon, Orchestrator};
    use micold_core::fleet::store::RegistryStore;
    use micold_orchestrator::fleet::registry_store::SqlRegistryStore;
    use micold_orchestrator::platform::store::StoreHandle;
    use std::path::Path;

    let dir = Arc::new(tempfile::tempdir().unwrap());
    let open = |dir: &Path| -> Arc<dyn RegistryStore> {
        Arc::new(SqlRegistryStore::new(
            StoreHandle::open_sqlite(dir).unwrap(),
        ))
    };
    let path = dir.path().to_path_buf();
    let store = tokio::task::spawn_blocking(move || open(&path))
        .await
        .unwrap();
    let orchestrator = Orchestrator::start_with(Arc::clone(&dir), Arc::clone(&store)).await;
    let link = FakeDaemon::link(&orchestrator, &announcement("a")).await;
    record_when(&orchestrator, "a", |a| a["health"] == "online").await;
    drop(link);
    let started = std::time::Instant::now();
    loop {
        let store = Arc::clone(&store);
        let saved = tokio::task::spawn_blocking(move || store.load().unwrap().len())
            .await
            .unwrap();
        if saved == 1 {
            break;
        }
        assert!(started.elapsed() < std::time::Duration::from_secs(10));
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
    let dir = orchestrator.stop().await;
    let restarted = Orchestrator::start_with(dir, store).await;
    assert_eq!(
        record_when(&restarted, "a", |_| true).await["health"],
        "offline"
    );
}

/// The last handle dropping inside async code shuts its runtime down without a panic.
#[tokio::test]
async fn dropping_the_last_handle_inside_async_code_does_not_panic() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().to_path_buf();
    let handle = tokio::task::spawn_blocking(move || {
        micold_orchestrator::platform::store::StoreHandle::open_sqlite(&path).unwrap()
    })
    .await
    .unwrap();
    assert_eq!(Arc::strong_count(&handle), 1);
    drop(handle);
}
