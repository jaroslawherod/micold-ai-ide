//! #2689: the orchestrator and the listener build an in-cluster `kube::Client` at startup. The
//! binary links rustls with both the ring and the aws-lc-rs providers (ureq's `platform-verifier`
//! brings aws-lc-rs), so rustls cannot pick a process default and `kube::Client` panics on its first
//! TLS config: on kind both Deployments crash-looped (0/1, 0/2). Each entry point installs ring as
//! the process default first; this binary starts with none, like the real process.

#[test]
fn a_kube_client_builds_after_the_entry_points_install_the_provider() {
    assert!(
        rustls::crypto::CryptoProvider::get_default().is_none(),
        "this test needs a process without a default provider"
    );
    let build = || {
        let config = kube::Config::new("https://127.0.0.1:6443".parse().expect("url"));
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("runtime");
        // kube's connector needs a runtime context; the client is never used.
        let _guard = runtime.enter();
        kube::Client::try_from(config).map(drop)
    };
    let before = std::panic::catch_unwind(build);
    assert!(
        before.is_err(),
        "with two providers linked and none installed, building the client panics (the bug)"
    );
    micold_daemon::fleet::carrier::tls_files::install_process_provider();
    micold_daemon::fleet::carrier::tls_files::install_process_provider(); // idempotent
    build().expect("the client builds once ring is the process default");
}
