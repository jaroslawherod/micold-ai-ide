//! T033 (#2816, research R5; contracts/link-and-socket.md): work on repositories that are not the
//! project's own carries the project's access. A worker over two repositories asks its socket for
//! each one, on its first start, after a change in the settings and after its daemon restarted.
// unix-only: the fixtures run `git`, a task socket and the POSIX stand-in CLI.
#![cfg(unix)]

use std::path::{Path, PathBuf};
use std::sync::Arc;

use micold_core::coordination::unit::{NewUnit, UnitState};
use micold_core::coordination::work_order::{
    HandedToken, RepositoryGrant, TaskId, WorkspaceAccess,
};
use micold_core::fleet::record::TenantId;
use micold_core::fleet::store::UnitStore;
use micold_core::sessions::session::SessionId;
use micold_core::workspaces::project_identity::ProjectIdentity;
use micold_daemon::access::task_tokens::{ask_for, TASK_SOCK_ENV};
use micold_daemon::platform::state::DaemonState;
use micold_daemon::trackers::github_http::API_URL_ENV;
use micold_orchestrator::access::project_access::unit_at_location;
use micold_orchestrator::coordination::units_store::SqlUnitStore;
use micold_orchestrator::platform::runtime::Services;
use micold_orchestrator::platform::store::StoreHandle;
use micold_orchestrator::workspaces::projects_store::SqlProjectStore;
use serde_json::{json, Value};

use crate::access_start::{coordinator_of_a_ready_project, SESSION};
use crate::linked_daemon::Daemon;
use crate::structured::fake_stream_cli;
use crate::ws_clone_token::{daemon_with_room, stand, Stand, ORG_TOKEN};
use crate::ws_session_token::{eventually, project_of, with_origin};
use crate::ws_stateless_restart::leave_running_session;
use crate::ws_support::{fast, Api, Ws};

/// The project and its own repository; on github.com, where a push needs a token.
const PROJECT: &str = "remote:github.com/max-speed/app";
const APP: &str = "github.com/max-speed/app";
const LIB: &str = "github.com/acme/lib";
const LIB_TOKEN: &str = "fake-good-token-of-acme";

/// [`coordinator_of_a_ready_project`] whose project also has the repository [`LIB`], another
/// project of the same daemon, which `d1` keeps in `lib`.
struct Shop {
    api: Api,
    stand: Stand,
    lib: tempfile::TempDir,
    d: Daemon,
    ws: Ws,
    coordinator: String,
}

async fn asked(ws: &mut Ws, request: Value, want: &str) -> Value {
    let reply = ws.ask(request).await;
    assert_eq!(reply["type"], want, "{reply}");
    reply
}

async fn shop(data: &Path) -> Shop {
    let (identity, url) = (format!("remote:{LIB}"), format!("https://{LIB}.git"));
    // Nobody answers there: a token that is there is not verified, which stops no start.
    std::env::set_var(API_URL_ENV, "http://127.0.0.1:9");
    fake_stream_cli();
    let stand = stand();
    with_origin(stand.home.path(), &format!("https://{APP}.git"));
    let lib = tempfile::tempdir().unwrap();
    crate::mcp::init_repo(lib.path());
    with_origin(lib.path(), &url);
    let api = Api::start_with_tokens(fast(), |_, _| {}).await;
    let d = daemon_with_room(&api, &stand).await;
    d.state.set_pasted_data_dir(data.to_path_buf());
    d.state.go_stateless(data);
    let coordinator = coordinator_of_a_ready_project(&api, PROJECT).await;
    let mut ws = api.client().await;
    let at = lib.path().to_str().unwrap();
    asked(
        &mut ws,
        json!({"id":10,"type":"add_project","daemon":"d1","path":at}),
        "ok",
    )
    .await;
    project_of(&mut ws, "acme/lib").await;
    for (project, at) in [
        (PROJECT, stand.home.path().to_str().unwrap()),
        (identity.as_str(), at),
    ] {
        asked(
            &mut ws,
            json!({"id":11,"type":"update_project","project":project,
                "patch":{"placements":[{"daemon":"d1","path":at}]}}),
            "project_registry",
        )
        .await;
    }
    // A mapped token is used for every repository of the project; with none, each has its owner's.
    asked(
        &mut ws,
        json!({"id":12,"type":"update_project","project":PROJECT,"patch":{"token":null}}),
        "project_registry",
    )
    .await;
    asked(
        &mut ws,
        json!({"id":12,"type":"add_project_repository","project":PROJECT,"url":url}),
        "project_registry",
    )
    .await;
    Shop {
        api,
        stand,
        lib,
        d,
        ws,
        coordinator,
    }
}

impl Shop {
    async fn token(&mut self, name: &str, value: &str, owner: &str) -> String {
        let reply = asked(
            &mut self.ws,
            json!({"id":13,"type":"add_github_token","name":name,"value":value,"owner":owner}),
            "github_token_list",
        )
        .await;
        let tokens = reply["tokens"].as_array().unwrap();
        let added = tokens.iter().find(|t| t["name"] == name).unwrap();
        added["id"].as_str().unwrap().to_owned()
    }

    async fn call(&self, tool: &str, args: Value) -> Result<String, String> {
        let gateway = self.d.state.peer_gateway().expect("a linked daemon");
        gateway
            .coordinator_call(SESSION.to_owned(), tool.to_owned(), args.to_string())
            .await
            .map_err(|refused| format!("{}: {}", refused.code, refused.message))
    }

    /// The coordinator starts work on `branch`, once the daemon's first facts give it room.
    async fn start(&self, branch: &str) {
        let args = json!({"project":PROJECT,"branch":branch});
        let mut last = Ok(String::new());
        for _ in 0..200 {
            last = self.call("create_worktree", args.clone()).await;
            if !matches!(&last, Err(why) if why.starts_with("no_capacity")) {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(50)).await;
        }
        last.unwrap();
    }

    /// The hand-overs recorded so far, the newest first: the actor, the token's name and the project of each.
    fn handed(&self) -> Vec<String> {
        crate::ws_upstreams::audit_rows(self.api.orchestrator.dir.path())
            .iter()
            .filter(|r| r.action == "token.handed")
            .map(|r| format!("{} {} {:?}", r.actor, r.target, r.detail))
            .collect()
    }
}

/// The environment the session in `cwd` was started with, once it is.
pub(crate) async fn started_in(cwd: &Path) -> String {
    let record = cwd.join("env-record");
    eventually("the session's environment", || {
        std::fs::read_to_string(&record).is_ok_and(|env| env.ends_with('\n'))
    })
    .await;
    std::fs::read_to_string(&record).unwrap()
}

/// What the socket in `env` answers for `repository`, to this process as to the session's own.
fn answer(env: &str, repository: &str) -> Result<String, String> {
    let sock = env
        .lines()
        .find_map(|l| l.strip_prefix(&format!("{TASK_SOCK_ENV}=")))
        .map(PathBuf::from)
        .ok_or("no task in the environment")?;
    micold_core::access::socket_peers::register(std::process::id(), &sock);
    ask_for(&sock, Some(repository)).map(|token| token.expose().to_owned())
}

async fn answers(env: &str, want: [(&str, &str); 2]) {
    for (repository, token) in want {
        eventually(&format!("{repository} is answered with its token"), || {
            answer(env, repository).as_deref() == Ok(token)
        })
        .await;
    }
}

/// The one workspace root below `data`.
fn root_of(data: &Path) -> PathBuf {
    let roots = std::fs::read_dir(data.join("workspaces")).unwrap();
    let mut roots: Vec<_> = roots.map(|e| e.unwrap().path()).collect();
    assert_eq!(roots.len(), 1, "{roots:?}");
    roots.remove(0)
}

#[tokio::test(flavor = "multi_thread")]
async fn a_worker_over_two_repositories_has_each_ones_token_from_its_start_to_after_a_restart() {
    let _quiet = crate::support::children_quiet().await;
    let data = tempfile::tempdir().unwrap();
    let mut shop = shop(data.path()).await;
    let lib_token = shop.token("acme", LIB_TOKEN, "acme").await;

    shop.start("feat").await;
    let root = root_of(data.path());
    let env = started_in(&root).await;
    assert!(env.contains("GIT_AUTHOR_EMAIL=ada@example.com"), "{env}");
    for value in [ORG_TOKEN, LIB_TOKEN] {
        assert!(!env.contains(value), "a value in the environment");
    }
    let own = (APP, ORG_TOKEN);
    answers(&env, [own, (LIB, LIB_TOKEN)]).await;
    let handed = shop.handed();
    let coordinator = format!("coordinator:{}", shop.coordinator);
    for token in ["org", "acme"] {
        assert!(
            handed
                .iter()
                .any(|r| r.starts_with(&coordinator) && r.contains(token) && r.contains(PROJECT)),
            "{token}: {handed:?}"
        );
    }

    // Its work is reported done, and its session goes on: a replaced value, a removed token and
    // its access after a restart reach it all the same.
    let at = shop.api.orchestrator.dir.path().to_owned();
    let done = tokio::task::spawn_blocking(move || {
        let units = SqlUnitStore::new(StoreHandle::open_sqlite(&at).unwrap(), TenantId::default());
        let unit = units.units().unwrap().remove(0);
        units.set_state(&unit.record.id, UnitState::Done).unwrap();
    });
    done.await.unwrap();
    let replacement = "fake-good-replacement-of-acme";
    asked(
        &mut shop.ws,
        json!({"id":20,"type":"replace_github_token","token":lib_token,"value":replacement,
            "owner":"acme"}),
        "github_token_list",
    )
    .await;
    answers(&env, [own, (LIB, replacement)]).await;
    asked(
        &mut shop.ws,
        json!({"id":21,"type":"remove_github_token","token":lib_token,"confirm":true}),
        "github_token_list",
    )
    .await;
    eventually("the removed token is served no more", || {
        answer(&env, LIB).is_err()
    })
    .await;
    assert_eq!(answer(&env, APP).as_deref(), Ok(ORG_TOKEN));

    // The daemon restarts, with nothing in memory, and resumes the worker by itself with what the
    // settings say now.
    shop.token("acme-2", LIB_TOKEN, "acme").await;
    let before = shop.handed().len();
    let session = shop.d.state.sessions_for(&root)[0].id;
    shop.d.drop_link();
    leave_running_session(data.path(), &root, session.to_string().parse().unwrap());
    std::fs::remove_file(root.join("env-record")).unwrap();
    let state = Arc::new(DaemonState::new(
        micold_daemon::platform::catalog::Catalog::ephemeral(),
    ));
    state.set_pasted_data_dir(data.path().to_path_buf());
    state.go_stateless(data.path());
    // Its hooks' deny rules are read from the worktrees again.
    let harness = shop.lib.path().join(".claude/worktrees/feat/.claude");
    std::fs::create_dir_all(&harness).unwrap();
    let denied = r#"{"permissions":{"deny":["Read(./secrets/**)"]}}"#;
    std::fs::write(harness.join("settings.json"), denied).unwrap();
    let hooks = data.path().join("hooks");
    let (receiver, _listener) = micold_daemon::sessions::hooks::HookReceiver::bind(hooks)
        .await
        .unwrap();
    let settings = receiver.settings_file(session);
    state.set_hooks(receiver);
    let again = Daemon::link_announcing(&shop.api.orchestrator, "d1", Arc::clone(&state), |a| {
        a.boot_id = Some("boot-2".to_owned());
    });
    again.listed_online(&shop.api.orchestrator).await;
    let env = started_in(&root).await;
    assert!(env.contains("GIT_AUTHOR_EMAIL=ada@example.com"), "{env}");
    answers(&env, [own, (LIB, LIB_TOKEN)]).await;
    let settings = std::fs::read_to_string(settings).unwrap();
    assert!(settings.contains("Read(./lib/secrets/**)"), "{settings}");
    let mut since = shop.handed();
    since.truncate(since.len() - before);
    assert!(!since.is_empty());
    assert!(
        since.iter().all(|r| r.starts_with("orchestrator ")),
        "{since:?}"
    );
    drop((shop.stand, shop.lib));
}

/// The project's only repository is another project's own: its worker is at a location of that
/// project, and still has this one's token and author, also when either changes.
#[tokio::test(flavor = "multi_thread")]
async fn a_worker_on_another_projects_repository_has_its_own_projects_access() {
    let _quiet = crate::support::children_quiet().await;
    let data = tempfile::tempdir().unwrap();
    let mut shop = shop(data.path()).await;
    let lib_token = shop.token("acme", LIB_TOKEN, "acme").await;
    let listed = asked(
        &mut shop.ws,
        json!({"id":20,"type":"list_project_registry"}),
        "project_registry",
    )
    .await;
    let projects = listed["projects"].as_array().unwrap();
    let app = projects.iter().find(|p| p["identity"] == PROJECT).unwrap();
    let repositories = app["repositories"].as_array().unwrap();
    let id_of = |label: &str| {
        let one = repositories.iter().find(|r| r["label"] == label);
        one.unwrap()["id"].as_str().unwrap().to_owned()
    };
    let (own, lib) = (id_of("app"), id_of("lib"));
    for request in [
        json!({"id":21,"type":"set_project_harness","project":PROJECT,"repository":lib}),
        json!({"id":22,"type":"remove_project_repository","project":PROJECT,"repository":own}),
        // The project maps the token it uses there; the repository's own project has none mapped.
        json!({"id":23,"type":"update_project","project":PROJECT,"patch":{"token":lib_token}}),
        json!({"id":24,"type":"update_project","project":format!("remote:{LIB}"),"patch":{
            "git_identity":{"name":"Lib","email":"lib@example.com"}}}),
    ] {
        asked(&mut shop.ws, request, "project_registry").await;
    }

    shop.start("feat").await;
    let worktree = shop.lib.path().join(".claude/worktrees/feat");
    let env = started_in(&worktree).await;
    assert!(env.contains("GIT_AUTHOR_EMAIL=ada@example.com"), "{env}");
    eventually("its token", || {
        answer(&env, LIB).as_deref() == Ok(LIB_TOKEN)
    })
    .await;
    let handed = shop.handed();
    assert!(
        !handed.is_empty() && handed.iter().all(|r| r.contains(PROJECT)),
        "{handed:?}"
    );

    // Nothing says whose the work is any more but the unit: a change of the project reaches it.
    let other = "fake-good-other-token-of-acme";
    let other_id = shop.token("other", other, "acme").await;
    asked(
        &mut shop.ws,
        json!({"id":25,"type":"update_project","project":PROJECT,"patch":{"token":other_id}}),
        "project_registry",
    )
    .await;
    eventually("the token the project maps now", || {
        answer(&env, LIB).as_deref() == Ok(other)
    })
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_start_names_the_repository_that_has_no_token() {
    let data = tempfile::tempdir().unwrap();
    let shop = shop(data.path()).await;
    let refused = shop
        .call(
            "create_worktree",
            json!({"project":PROJECT,"branch":"feat"}),
        )
        .await
        .unwrap_err();
    assert!(refused.starts_with("access_missing"), "{refused}");
    assert!(refused.contains("lib"), "{refused}");
    assert!(!data.path().join("workspaces").exists());
}

/// A unit this daemon does not have, as one whose volume was replaced.
#[test]
fn a_hold_for_a_unit_the_daemon_does_not_have_holds_nothing() {
    let data = tempfile::tempdir().unwrap();
    let state = DaemonState::new(micold_daemon::platform::catalog::Catalog::ephemeral());
    state.set_pasted_data_dir(data.path().to_path_buf());
    let token = micold_core::access::scoped_credential::SecretToken::new(ORG_TOKEN);
    let access = WorkspaceAccess {
        rules: None,
        task_id: TaskId::for_location("workspace-u1"),
        git_identity: None,
        auto_fix: None,
        grants: vec![RepositoryGrant {
            repository: APP.to_owned(),
            token: Some(HandedToken::new("org", token)),
        }],
    };
    let worktrees = [("app".to_owned(), data.path().to_path_buf())];
    let hold = || state.hold_workspace("u1", SessionId::new(), &worktrees, "app", &access);
    assert_eq!(hold().unwrap_err().kind(), std::io::ErrorKind::NotFound);
    // Its root is there, its session is not.
    std::fs::create_dir_all(data.path().join("workspaces/u1")).unwrap();
    assert_eq!(hold().unwrap_err().kind(), std::io::ErrorKind::NotFound);
    assert!(state.task_tokens().held().is_empty());
}

/// Two projects had work on one branch of a repository: the repository's own project and another
/// one that names it. Whose session is there is the running one's, else the last one's.
#[test]
fn a_location_belongs_to_the_running_unit_or_else_to_the_last_one() {
    let lib = format!("remote:{LIB}");
    // Who worked there, in order, and whose the location is; `true` is a unit that still runs.
    for (units, whose) in [
        (vec![], &*lib),
        (vec![(PROJECT, false)], PROJECT),
        (vec![(PROJECT, false), (&lib, true)], &lib),
        (vec![(&lib, true), (PROJECT, false)], &lib),
        (vec![(PROJECT, false), (&lib, false)], &lib),
        (vec![(&lib, false), (PROJECT, false)], PROJECT),
        (vec![(PROJECT, true), (&lib, false)], PROJECT),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let db = StoreHandle::open_sqlite(dir.path()).unwrap();
        let clock = crate::support::TestClock::new(1);
        let services = Services::open(Arc::clone(&db), dir.path(), Arc::clone(&clock) as _);
        let services = services.unwrap();
        let projects = SqlProjectStore::new(Arc::clone(&db), TenantId::default());
        for identity in [PROJECT, &lib] {
            assert!(projects.ensure(identity, "d1", "/srv/p").unwrap());
        }
        let url = format!("https://{LIB}.git");
        projects.add_repository(PROJECT, &url).unwrap();
        let store = SqlUnitStore::new(Arc::clone(&db), TenantId::default());
        for (at, (project, runs)) in units.iter().enumerate() {
            let made = NewUnit::new(*project, "feat/x", "d1").unwrap();
            let made = store.start_unit(made).unwrap();
            let id = &made.record.id;
            let made_at = format!("UPDATE units SET created_at = {at} WHERE id = '{id}'");
            let written = db.block_on(async { sqlx::query(&made_at).execute(db.pool()).await });
            written.unwrap().unwrap();
            if !runs {
                store.set_state(&made.record.id, UnitState::Done).unwrap();
            }
        }
        let repository = ProjectIdentity::new(lib.clone()).unwrap();
        let of = |daemon: &str, dir: &str| {
            let at = format!("{daemon}:{lib}#{dir}");
            let unit = unit_at_location(&services.coordination, daemon, &repository, &at, dir);
            let project = unit.unwrap().map(|unit| unit.record.project);
            project.unwrap_or_else(|| lib.clone())
        };
        assert_eq!(of("d1", "feat-x"), whose, "{units:?}");
        assert_eq!(of("d1", "feat-y"), lib, "another branch");
        assert_eq!(of("d2", "feat-x"), lib, "another daemon");
    }
}
