//! US1 scenario 3 and US3 scenario 3 (T031): a worker over a project with two repositories of two
//! owners uses each repository's own token for git and `gh`, commits as the project's author in
//! both, and still does after its daemon restarted. The fake accepts each token on its own
//! repository only, so a wrong one is refused as GitHub would.

use micold_e2e::fleet::cluster::Cluster;
use micold_e2e::platform::env::cluster_or_skip;
use serde_json::json;

use crate::gh;
use crate::restart::{forget, replace_the_processes, resumed, seed};
use crate::rig::{clone_on_both, start_worker, Running, Worker};
use crate::session::{alone, clear_token, enqueue, run_in, set_author, stamp, Repository, AUTHOR};
use crate::support::{cloned_project, forget_tokens_of, ok, ready, Api, DAEMONS, IDENTITY};

const OTHER_OWNER: &str = "globex";
/// Private on the fake (`deploy/e2e/fake-github.yaml`): even a read of it needs its token.
const OTHER: &str = "https://github.com/globex/app";

/// One of the worker's repositories: its directory below the workspace, its name and its token.
struct Own {
    directory: &'static str,
    repository: &'static str,
    token: String,
}

/// What does not work in the worker's repositories, one line each.
fn missing(api: &Api, cluster: &Cluster, worker: &Worker, all: &[Own]) -> Vec<String> {
    let stamp = stamp();
    let author = format!("{0} <{1}>|{0} <{1}>", AUTHOR.0, AUTHOR.1);
    let mut failed = Vec::new();
    for own in all {
        let Own {
            directory,
            repository,
            token,
        } = own;
        let mut check = |what: &str, line: &str, expected: &dyn Fn(&str) -> bool| {
            let (succeeded, printed) =
                run_in(cluster, worker, &format!("cd {directory} && {line}"));
            if !(succeeded && expected(&printed)) {
                failed.push(format!(
                    "{repository}: {what}: `{line}` printed {printed:?}"
                ));
            }
            printed
        };
        check(
            "gh cannot read it",
            &format!("GH_HOST=github.com gh api repos/{repository} --jq .full_name"),
            &|p| p == *repository,
        );
        check("git cannot fetch", "git fetch -q origin", &|_| true);
        check(
            "the commit is not the project's author's",
            "git commit --allow-empty -qm several && git log -1 --format='%an <%ae>|%cn <%ce>'",
            &|p| p == author,
        );
        let pushed = check(
            "it was not pushed",
            &format!("git push -q origin HEAD:refs/heads/several-{stamp} && git rev-parse HEAD"),
            &|_| true,
        );
        let with = api.fake_control("/__pushes", None);
        let recorded = with.as_array().is_some_and(|rows| {
            rows.iter().any(|p| {
                p["repo"] == json!(repository)
                    && p["commit"] == json!(pushed)
                    && p["token"] == json!(token)
            })
        });
        if !recorded {
            failed.push(format!("{repository}: no push with its own token"));
        }
    }
    failed
}

#[test]
fn a_worker_over_two_repositories_uses_each_ones_own_token() {
    let Some(cluster) = cluster_or_skip("access::repos") else {
        return;
    };
    let _alone = alone();
    ready(&cluster);
    let first = Api::open(&cluster);
    gh::reaches_the_fake(&cluster);
    let stamp = stamp();
    clear_token(&first);
    let mut ws = first.connect();
    forget_tokens_of(&first, &mut ws, OTHER_OWNER);
    let both = ["octo", OTHER_OWNER].map(|owner| format!("fake-good-{owner}-{stamp}"));
    for (owner, token) in ["octo", OTHER_OWNER].iter().zip(&both) {
        ok(
            ws.ask(
                json!({"type":"add_github_token","name":format!("{owner}-{stamp}"),
                "value":token,"owner":owner}),
            )
            .expect("add_github_token"),
            "add_github_token",
        );
    }
    let bind = |token: &str, repos: &[&str]| {
        first.fake_control("/__bind", Some(&json!({"token":token,"repos":repos})));
    };
    bind(&both[0], &["octo/repo", "octo/second"]);
    bind(&both[1], &["globex/app"]);
    clone_on_both(&first);
    for daemon in *DAEMONS {
        cloned_project(&first, &mut ws, daemon, OTHER);
    }
    set_author(&first, Some(AUTHOR));
    let second = Repository::add(&first, OTHER, "app");
    let [octo, globex] = both;
    let own = [
        Own {
            directory: "repo",
            repository: "octo/repo",
            token: octo,
        },
        Own {
            directory: "app",
            repository: "globex/app",
            token: globex,
        },
    ];

    let coordinator = Running::start(&cluster, &first, &format!("several-{stamp}"), &[IDENTITY]);
    let task = enqueue(&coordinator, &format!("several {stamp}"));
    let worker = start_worker(&cluster, &first, &coordinator, &task);
    let mut failed = missing(&first, &cluster, &worker, &own);

    let (_, root) = run_in(&cluster, &worker, "pwd -P");
    seed(&first, &worker);
    let api = replace_the_processes(&cluster);
    let again = resumed(&api, &worker, &root);
    failed.extend(
        missing(&api, &cluster, &again, &own)
            .into_iter()
            .map(|f| format!("after the restart: {f}")),
    );
    // As in `restart`, the worker stays: its coordinator, which alone may end it, is gone.
    forget(coordinator, &api);
    second.remove(&api);

    assert!(
        failed.is_empty(),
        "{} checks failed:\n{}\n{}",
        failed.len(),
        failed.join("\n"),
        api.diagnostics()
    );
}
