//! US5: the refresh cookie rotates; an old one is a replay and revokes its family; the Origin is
//! checked.

use micold_e2e::fleet::cluster::signed_in_of;
use micold_e2e::platform::env::cluster_or_skip;

use crate::support::{Api, ORIGIN};

#[test]
fn refresh_rotates_and_the_old_cookie_then_revokes_its_family() {
    let Some(cluster) =
        cluster_or_skip("refresh_rotates_and_the_old_cookie_then_revokes_its_family")
    else {
        return;
    };
    let api = Api::open(&cluster);
    let first = api.sign_in();
    let second = signed_in_of(&api.refresh(&first.refresh_cookie, Some(ORIGIN)))
        .expect("the refresh rotates");
    assert_ne!(first.refresh_cookie, second.refresh_cookie);
    assert_ne!(first.access_token, second.access_token);
    assert_eq!(
        api.refresh(&first.refresh_cookie, Some(ORIGIN)).status,
        401,
        "the old cookie is a replay"
    );
    assert_eq!(
        api.refresh(&second.refresh_cookie, Some(ORIGIN)).status,
        401,
        "the replay revoked the family"
    );
    // Another sign-in is another family and is unaffected.
    let other = api.sign_in();
    assert_eq!(api.refresh(&other.refresh_cookie, Some(ORIGIN)).status, 200);
}

#[test]
fn refresh_needs_an_allowed_origin() {
    let Some(cluster) = cluster_or_skip("refresh_needs_an_allowed_origin") else {
        return;
    };
    let api = Api::open(&cluster);
    let signed_in = api.sign_in();
    assert_eq!(api.refresh(&signed_in.refresh_cookie, None).status, 403);
    assert_eq!(
        api.refresh(&signed_in.refresh_cookie, Some("http://evil.example"))
            .status,
        403
    );
    // Neither refused call spent the cookie.
    assert_eq!(
        api.refresh(&signed_in.refresh_cookie, Some(ORIGIN)).status,
        200
    );
}
