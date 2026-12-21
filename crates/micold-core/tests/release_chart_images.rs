//! The release workflow builds and signs the two chart images (#1740, FR-001, US1-4).
//!
//! `orchestrator-image`, `web-image` and `chart-images-manifest` must exist, `publish` must wait for
//! the manifest job (which waits for both image jobs), and none of them may attach a release asset:
//! images go to GHCR, so `release_publishes_complete_sets.rs` (which keys on `gh release upload`)
//! would not notice a missing `needs:` for them. This file is that notice.
//!
//! Text scan, like `release_publishes_complete_sets.rs`: job ids sit at two-space indent.

use std::fs;
use std::path::Path;

const JOBS: [&str; 3] = ["orchestrator-image", "web-image", "chart-images-manifest"];

fn workflow() -> String {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.github/workflows/release.yml");
    fs::read_to_string(&path).unwrap_or_else(|e| panic!("read {}: {e}", path.display()))
}

/// The body of top-level job `id`, comment lines dropped, or `None`.
fn job_body(source: &str, id: &str) -> Option<String> {
    let header = format!("  {id}:");
    let mut lines = source.lines().skip_while(|l| *l != header);
    lines.next()?;
    let body: Vec<&str> = lines
        .take_while(|l| {
            !(l.starts_with("  ")
                && !l.starts_with("   ")
                && !l.trim().is_empty()
                && !l.trim_start().starts_with('#'))
        })
        .filter(|l| !l.trim_start().starts_with('#'))
        .collect();
    Some(body.join("\n"))
}

#[test]
fn the_three_chart_image_jobs_exist() {
    let source = workflow();
    for id in JOBS {
        assert!(
            job_body(&source, id).is_some(),
            "release.yml has no `{id}:` job"
        );
    }
}

#[test]
fn publish_waits_for_the_manifest_job_and_the_manifest_for_both_images() {
    let source = workflow();
    let publish = job_body(&source, "publish").expect("publish job");
    let needs = |body: &str| {
        body.lines()
            .find(|l| l.trim_start().starts_with("needs:"))
            .unwrap_or_else(|| panic!("no needs: in\n{body}"))
            .to_string()
    };
    assert!(
        needs(&publish).contains("chart-images-manifest"),
        "`publish` must list chart-images-manifest in needs: a failed image must not publish the release"
    );
    let manifest = job_body(&source, "chart-images-manifest").expect("manifest job");
    let manifest_needs = needs(&manifest);
    for id in ["orchestrator-image", "web-image"] {
        assert!(
            manifest_needs.contains(id),
            "`chart-images-manifest` must need {id}"
        );
    }
}

#[test]
fn the_manifest_job_signs_by_digest_with_a_keyless_identity() {
    let source = workflow();
    let manifest = job_body(&source, "chart-images-manifest").expect("manifest job");
    assert!(
        manifest.contains("id-token: write"),
        "keyless signing needs id-token: write"
    );
    assert!(
        manifest.contains("cosign sign --yes"),
        "the images must be cosign-signed"
    );
    assert!(
        manifest.contains("imagetools create"),
        "the :<version> index is composed with buildx"
    );
}

#[test]
fn the_chart_image_jobs_attach_no_release_asset() {
    let source = workflow();
    for id in JOBS {
        let body = job_body(&source, id).unwrap_or_default();
        assert!(
            !body.contains("gh release upload"),
            "`{id}` uploads a release asset; images go to GHCR, not the draft release"
        );
    }
}
