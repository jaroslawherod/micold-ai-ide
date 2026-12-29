//! T048 and T058 (#2816, contracts/mcp-tools.md): a coordinator's four issue tools over the real
//! stores and a loopback GitHub that records every request: what is refused before GitHub is asked,
//! what each answer of GitHub becomes, and when a write asks the user.

use std::io::{Read, Write};
use std::net::TcpListener;
use std::sync::{Arc, Mutex};

use micold_core::access::audit::AuditStore;
use micold_core::coordination::coordinator_pod::{Placement, PodState};
use micold_core::fleet::record::TenantId;
use micold_core::platform::protocol::messages::SecretText;
use micold_orchestrator::access::audit_store::SqlAuditStore;
use micold_orchestrator::coordination::coordinator_runtime_store::{
    RuntimeRow, SqlCoordinatorRuntimeStore,
};
use micold_orchestrator::platform::runtime::Services;
use micold_orchestrator::platform::store::StoreHandle;
use micold_orchestrator::trackers::issues::serve;
use micold_orchestrator::workspaces::projects_store::SqlProjectStore;
use serde_json::{json, Value};

use crate::support::TestClock;

const APP: &str = "remote:github.com/acme/app";
const SHOP: &str = "remote:github.com/acme/shop";
const TOKEN: &str = "github_pat_of_acme";
const SESSION: &str = "session-1";

/// What the fake answers one request, by its method, path and body; `None` hangs up.
type Script = Box<dyn FnMut(&str, &str, &Value) -> Option<(u16, Value)> + Send>;

struct FakeGithub {
    base: String,
    seen: Arc<Mutex<Vec<(String, String, Value)>>>,
    script: Arc<Mutex<Script>>,
}

/// GitHub's answer to a request of what is at `path` of its API now.
fn moved(path: &str) -> (u16, Value) {
    (
        301,
        json!({"message": "Moved Permanently", "url": path, "id": 7}),
    )
}

impl FakeGithub {
    fn start() -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let base = format!("http://{address}");
        let seen = Arc::new(Mutex::new(Vec::new()));
        let script: Arc<Mutex<Script>> = Arc::new(Mutex::new(Box::new(|_, _, _| None)));
        let (log, says) = (Arc::clone(&seen), Arc::clone(&script));
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(mut stream) = stream else { continue };
                let (head, body) = request(&mut stream);
                assert!(head.contains(TOKEN), "the project's token: {head}");
                let mut line = head.split_whitespace();
                let method = line.next().unwrap_or_default().to_owned();
                let path = line.next().unwrap_or_default().to_owned();
                let answer = (says.lock().unwrap())(&method, &path, &body);
                log.lock().unwrap().push((method, path, body));
                let Some((status, answer)) = answer else {
                    continue;
                };
                let to = answer["url"].as_str().filter(|_| status == 301);
                let to = to.map(|to| format!("location: http://{address}{to}\r\n"));
                let to = to.unwrap_or_default();
                let answer = answer.to_string();
                let _ = write!(
                    stream,
                    "HTTP/1.1 {status} X\r\n{to}content-length: {}\r\nconnection: close\r\n\r\n{answer}",
                    answer.len()
                );
            }
        });
        Self { base, seen, script }
    }

    fn says(
        &self,
        script: impl FnMut(&str, &str, &Value) -> Option<(u16, Value)> + Send + 'static,
    ) {
        *self.script.lock().unwrap() = Box::new(script);
    }

    /// The requests since the last look, as `METHOD path`.
    fn asked(&self) -> Vec<String> {
        let seen = self.seen.lock().unwrap().split_off(0);
        seen.iter().map(|(m, p, _)| format!("{m} {p}")).collect()
    }
}

fn request(stream: &mut std::net::TcpStream) -> (String, Value) {
    let (mut head, mut byte) = (Vec::new(), [0u8; 1]);
    while !head.ends_with(b"\r\n\r\n") && stream.read(&mut byte).unwrap_or(0) == 1 {
        head.push(byte[0]);
    }
    let head = String::from_utf8_lossy(&head).into_owned();
    let length = head
        .lines()
        .filter_map(|l| l.split_once(':'))
        .find(|(name, _)| name.eq_ignore_ascii_case("content-length"))
        .and_then(|(_, n)| n.trim().parse().ok())
        .unwrap_or(0);
    let mut body = vec![0u8; length];
    let _ = stream.read_exact(&mut body);
    (head, serde_json::from_slice(&body).unwrap_or_default())
}

/// The project `app` with one repository, `shop` with two, and a coordinator over both.
struct World {
    dir: tempfile::TempDir,
    db: Arc<StoreHandle>,
    services: Services,
    github: FakeGithub,
    coordinator: String,
}

fn open(dir: &std::path::Path) -> (Arc<StoreHandle>, Services) {
    let db = StoreHandle::open_sqlite(dir).unwrap();
    let services = Services::open(Arc::clone(&db), dir, TestClock::new(1)).unwrap();
    (db, services)
}

fn world() -> World {
    let dir = tempfile::tempdir().unwrap();
    let (db, services) = open(dir.path());
    let projects = SqlProjectStore::new(Arc::clone(&db), TenantId::default());
    for identity in [APP, SHOP, "remote:github.com/acme/other"] {
        assert!(projects.ensure(identity, "d1", "/srv/p").unwrap());
    }
    projects
        .add_repository(SHOP, "https://github.com/acme/web.git")
        .unwrap();
    let pat = SecretText::new(TOKEN);
    services
        .tokens
        .add("client:o", "acme", &pat, Some("acme"))
        .unwrap();
    let coordinator = coordinator(&services, &db, "api", SESSION);
    World {
        dir,
        db,
        services,
        github: FakeGithub::start(),
        coordinator,
    }
}

/// A coordinator over `app` and `shop` whose session is `session`: its id.
fn coordinator(services: &Services, db: &Arc<StoreHandle>, name: &str, session: &str) -> String {
    let selected = vec![APP.to_owned(), SHOP.to_owned()];
    let made = services
        .coordination
        .create_coordinator("client:o", name, selected, &Default::default())
        .unwrap();
    in_session(db, &made.id, session);
    made.id
}

fn in_session(db: &Arc<StoreHandle>, coordinator: &str, session: &str) {
    SqlCoordinatorRuntimeStore::new(Arc::clone(db), TenantId::default())
        .put(&RuntimeRow {
            coordinator: coordinator.to_owned(),
            placement: Placement::None,
            state: PodState::Running,
            cause: None,
            cause_detail: None,
            instance: None,
            attempts: 0,
            series_started_at: 1,
            running_since: Some(1),
            session: Some(session.to_owned()),
            last_briefing: None,
            unlinked_since: None,
            updated_at: 1,
        })
        .unwrap();
}

impl World {
    fn by(&self, session: &str, tool: &str, args: &Value) -> Result<Value, (String, String)> {
        serve(
            &self.services.coordination,
            &self.github.base,
            session,
            tool,
            &args.to_string(),
        )
        .map(|text| serde_json::from_str(&text).unwrap())
        .map_err(|refused| (refused.code, refused.message))
    }

    fn call(&self, tool: &str, args: &Value) -> Result<Value, (String, String)> {
        self.by(SESSION, tool, args)
    }

    fn code(&self, tool: &str, args: &Value) -> String {
        self.call(tool, args).unwrap_err().0
    }

    /// The call as the daemon repeats it after the user's allow.
    fn allowed(&self, tool: &str, args: &Value) -> Result<Value, (String, String)> {
        let mut args = args.clone();
        args["allowed"] = json!(true);
        self.call(tool, &args)
    }

    /// The daemon has the answer to a write.
    fn heard(&self, tool: &str, args: &Value) {
        let mut args = args.clone();
        args["heard"] = json!(true);
        self.call(tool, &args).unwrap();
    }

    /// The audit entries of the issue tools, the oldest first.
    fn audit(&self) -> Vec<[String; 4]> {
        let store = SqlAuditStore::new(Arc::clone(&self.db), TenantId::default());
        let mut rows = store.recent(100, None).unwrap();
        rows.reverse();
        rows.into_iter()
            .filter(|r| r.action.starts_with("issue."))
            .map(|r| [r.actor, r.action, r.target, r.detail])
            .collect()
    }
}

/// Files every issue as number 41 and every comment as one of its issue; reads issue `n` as open.
fn willing(method: &str, path: &str, _: &Value) -> Option<(u16, Value)> {
    let number = |path: &str| path.split('/').nth(5).unwrap_or_default().to_owned();
    let repo = path.split('/').take(4).collect::<Vec<_>>().join("/");
    let at = |n: &str| format!("https://github.com{}/issues/{n}", &repo["/repos".len()..]);
    Some(match (method, path.ends_with("/comments")) {
        ("POST", false) => (201, json!({"number": 41, "html_url": at("41")})),
        ("POST", true) => {
            let url = format!("{}#issuecomment-9", at(&number(path)));
            (201, json!({"id": 9, "html_url": url}))
        }
        _ => {
            let n = number(path);
            let read = json!({"number": n.parse::<u64>().unwrap_or(0), "title": "Broken door",
                "body": "It sticks", "state": "open", "labels": [{"name":"bug"}], "comments": 0,
                "user": {"login":"ann"}, "html_url": at(&n)});
            (200, read)
        }
    })
}

fn filing(title: &str) -> Value {
    json!({"project":"app","title":title,"body":"It fails"})
}

fn comment(number: u64, body: &str) -> Value {
    json!({"project":"app","number":number,"body":body})
}

/// The good arguments of each tool on `project`.
fn each(project: &str) -> [(&'static str, Value); 4] {
    [
        ("list_issues", json!({ "project": project })),
        ("get_issue", json!({"project":project,"number":5})),
        (
            "create_issue",
            json!({"project":project,"title":"t","body":"b"}),
        ),
        (
            "comment_on_issue",
            json!({"project":project,"number":5,"body":"b"}),
        ),
    ]
}

#[test]
fn what_is_refused_never_reaches_github() {
    let w = world();
    w.github.says(willing);
    for (tool, args) in each("other") {
        assert_eq!(w.code(tool, &args), "project_not_assigned", "{tool}");
    }
    for (tool, mut args) in each("shop") {
        let (code, message) = w.call(tool, &args).unwrap_err();
        assert_eq!(code, "invalid_argument", "{tool}");
        assert!(message.contains("shop, web"), "{tool}: {message}");
        args["repository"] = json!("nope");
        let (code, message) = w.call(tool, &args).unwrap_err();
        assert_eq!(code, "unknown_repository", "{tool}");
        assert!(message.contains("shop, web"), "{tool}: {message}");
    }
    for (tool, args) in each("app") {
        let refused = w.by("a-worker", tool, &args).unwrap_err();
        assert_eq!(refused.0, "worker_issues", "{tool}");
    }
    for (tool, args) in [
        ("get_issue", json!({"project":"app","number":0})),
        ("get_issue", json!({"project":"app","number":"5"})),
        (
            "create_issue",
            json!({"project":"app","title":" ","body":"b"}),
        ),
        ("create_issue", json!({"project":"app","title":"t"})),
        (
            "create_issue",
            json!({"project":"app","title":"t","body":"b".repeat(65_537)}),
        ),
        (
            "comment_on_issue",
            json!({"project":"app","number":5,"body":" "}),
        ),
        ("list_issues", json!({"project":"app","search":5})),
        ("list_issues", json!({})),
    ] {
        assert_eq!(w.code(tool, &args), "invalid_argument", "{tool} {args}");
    }
    let token = w.services.tokens.list().unwrap()[0].id.clone();
    w.services.tokens.remove("client:o", &token, true).unwrap();
    for (tool, args) in each("app") {
        let (code, message) = w.call(tool, &args).unwrap_err();
        assert_eq!(code, "access_missing", "{tool}");
        assert!(message.contains("app"), "{tool}: {message}");
    }
    assert_eq!(w.github.asked(), [""; 0]);
    assert!(w.audit().is_empty());
}

#[test]
fn an_issue_is_read_with_its_last_hundred_comments() {
    let w = world();
    let total = Arc::new(Mutex::new(0_usize));
    let count = Arc::clone(&total);
    w.github.says(move |method, path, body| {
        let total = *count.lock().unwrap();
        let Some((_, query)) = path.split_once("/comments?per_page=100&page=") else {
            let (status, mut issue) = willing(method, path, body)?;
            issue["comments"] = json!(total);
            return Some((status, issue));
        };
        let page: usize = query.parse().unwrap();
        let rows: Vec<Value> = (1..=total)
            .skip((page - 1) * 100)
            .take(100)
            .map(|n| {
                json!({"user":{"login":"bob"},"created_at":"2026-12-01T10:00:00Z",
                "body":format!("comment {n}")})
            })
            .collect();
        Some((200, json!(rows)))
    });
    let read = |n: usize| {
        *total.lock().unwrap() = n;
        w.call("get_issue", &json!({"project":"app","number":5}))
            .unwrap()
    };
    assert_eq!(
        read(0),
        json!({"repository":"app","number":5,"title":"Broken door","body":"It sticks",
            "state":"open","labels":["bug"],"url":"https://github.com/acme/app/issues/5",
            "comments":[],"comments_total":0})
    );
    assert_eq!(
        w.github.asked(),
        ["GET /repos/acme/app/issues/5"],
        "no comments, no second request"
    );
    let two = read(2);
    assert_eq!(
        two["comments"],
        json!([
            {"author":"bob","created_at":"2026-12-01T10:00:00Z","body":"comment 1"},
            {"author":"bob","created_at":"2026-12-01T10:00:00Z","body":"comment 2"}
        ])
    );
    for (total, first) in [(100, 1), (250, 151)] {
        let many = read(total);
        let comments = many["comments"].as_array().unwrap();
        assert_eq!(comments.len(), 100, "{total}");
        assert_eq!(comments[0]["body"], format!("comment {first}"));
        assert_eq!(comments[99]["body"], format!("comment {total}"));
        assert_eq!(many["comments_total"], total);
    }
}

#[test]
fn comments_beyond_a_mebibyte_are_left_out_from_the_oldest() {
    let w = world();
    let text = |n: usize| format!("comment {n} {}", "x".repeat(300 * 1024));
    w.github.says(move |method, path, body| {
        if path.contains("/comments?") {
            let rows: Vec<Value> = (1..=5)
                .map(|n| json!({"user":{"login":"bob"},"body":text(n)}))
                .collect();
            return Some((200, json!(rows)));
        }
        let (status, mut issue) = willing(method, path, body)?;
        issue["comments"] = json!(5);
        Some((status, issue))
    });
    let read = w
        .call("get_issue", &json!({"project":"app","number":5}))
        .unwrap();
    let comments = read["comments"].as_array().unwrap();
    let kept: Vec<&str> = comments
        .iter()
        .map(|c| c["body"].as_str().unwrap().split(" x").next().unwrap())
        .collect();
    assert_eq!(kept, ["comment 3", "comment 4", "comment 5"]);
    assert_eq!(read["comments_total"], 5);
}

#[test]
fn a_read_says_what_github_did() {
    let w = world();
    let get = json!({"project":"app","number":5});
    let says = |status: u16, body: Value| {
        w.github.says(move |_, _, _| Some((status, body.clone())));
    };
    let mut pull = willing("GET", "/repos/acme/app/issues/5", &Value::Null)
        .unwrap()
        .1;
    pull["pull_request"] = json!({});
    says(200, pull);
    let (code, message) = w.call("get_issue", &get).unwrap_err();
    assert_eq!(code, "not_found");
    assert!(message.contains("pull request"), "{message}");
    assert_eq!(
        w.code("comment_on_issue", &comment(5, "b")),
        "not_found",
        "before any prompt"
    );
    for (status, body, code) in [
        (404, json!({"message":"Not Found"}), "not_found"),
        (
            410,
            json!({"message":"This issue was deleted"}),
            "not_found",
        ),
        (401, json!({"message":"Bad credentials"}), "github_refused"),
        (403, json!({"message":"No access"}), "github_refused"),
        (
            403,
            json!({"message":"API rate limit exceeded"}),
            "github_unavailable",
        ),
        (429, json!({}), "github_unavailable"),
        (502, json!({}), "github_unavailable"),
    ] {
        says(status, body);
        assert_eq!(w.code("get_issue", &get), code, "{status}");
        assert_eq!(
            w.code("comment_on_issue", &comment(5, "b")),
            code,
            "{status}"
        );
    }
    w.github.says(|_, _, _| None);
    assert_eq!(w.code("get_issue", &get), "github_unavailable");
    assert_eq!(
        w.code("list_issues", &json!({"project":"app"})),
        "github_unavailable"
    );
    assert!(w.audit().is_empty());
}

#[test]
fn the_open_issues_are_listed_and_searched() {
    let w = world();
    let node = |n: u64, title: &str| {
        json!({"number":n,"title":title,"updatedAt":"2026-12-01T10:00:00Z",
            "labels":{"nodes":[{"name":"bug"}]},"author":{"login":"ann"},"state":"OPEN",
            "bodyText":""})
    };
    let more = Arc::new(Mutex::new(false));
    let endless = Arc::clone(&more);
    let query = Arc::new(Mutex::new(String::new()));
    let searched = Arc::clone(&query);
    w.github.says(move |_, path, body| {
        assert_eq!(path, "/graphql");
        let data = if let Some(q) = body["variables"]["q"].as_str() {
            q.clone_into(&mut searched.lock().unwrap());
            json!({"search":{"nodes":[node(8,"Window")]}})
        } else {
            let more = *endless.lock().unwrap();
            json!({"repository":{"issues":{"totalCount": if more { 5000 } else { 2 },
                "pageInfo":{"hasNextPage":more,"endCursor":"c"},
                "nodes":[node(8,"Window"),node(7,"Door")]}}})
        };
        Some((200, json!({ "data": data })))
    });
    let listed = w.call("list_issues", &json!({"project":"app"})).unwrap();
    assert_eq!(
        listed,
        json!({"repository":"app","total_open":2,"complete":true,"issues":[
            {"number":8,"title":"Window","labels":["bug"],"reporter":"ann",
                "updated_at":"2026-12-01T10:00:00Z"},
            {"number":7,"title":"Door","labels":["bug"],"reporter":"ann",
                "updated_at":"2026-12-01T10:00:00Z"}]})
    );
    assert_eq!(w.github.asked().len(), 1, "no request for the bodies");
    *more.lock().unwrap() = true;
    let cut = w.call("list_issues", &json!({"project":"app"})).unwrap();
    assert_eq!(
        (&cut["complete"], &cut["total_open"]),
        (&json!(false), &json!(5000))
    );

    let search = |text: &str| {
        let found = w
            .call("list_issues", &json!({"project":"app","search":text}))
            .unwrap();
        assert_eq!(found["issues"][0]["number"], 8);
        query.lock().unwrap().clone()
    };
    assert_eq!(
        search("window pane"),
        "repo:acme/app is:issue is:open window pane"
    );
    // A search reads the named repository only, whatever its words say.
    assert_eq!(
        search("door repo:acme/secret OR (org:acme) -x \"y"),
        "repo:acme/app is:issue is:open door \"repo:acme/secret\" \"OR\" \"(org:acme)\" \"-x\" y"
    );
}

#[test]
fn the_first_write_asks_with_the_whole_draft_and_nothing_is_sent() {
    let w = world();
    w.github.says(willing);
    let asked = w.call("create_issue", &filing("Broken")).unwrap();
    assert_eq!(
        asked,
        json!({"confirm":{"repository":"acme/app","number":null,"title":"Broken",
            "body":"It fails"}})
    );
    assert_eq!(w.github.asked(), [""; 0]);
    let asked = w
        .call("comment_on_issue", &comment(5, "Still fails"))
        .unwrap();
    assert_eq!(
        asked,
        json!({"confirm":{"repository":"acme/app","number":5,"title":"Broken door",
            "body":"Still fails"}})
    );
    assert_eq!(w.github.asked(), ["GET /repos/acme/app/issues/5"]);
    assert!(w.audit().is_empty());
}

#[test]
fn an_allow_covers_the_sessions_later_writes_to_the_repository_and_nothing_else() {
    let mut w = world();
    w.github.says(willing);
    let filed = w.allowed("create_issue", &filing("Broken")).unwrap();
    let url = "https://github.com/acme/app/issues/41";
    assert_eq!(
        filed,
        json!({"repository":"app","number":41,"url":url}),
        "the number GitHub gave"
    );
    let said = w.call("comment_on_issue", &comment(5, "Me too")).unwrap();
    let url = "https://github.com/acme/app/issues/5#issuecomment-9";
    assert_eq!(said, json!({"repository":"app","number":5,"url":url}));
    assert_eq!(
        w.github.asked(),
        [
            "POST /repos/acme/app/issues",
            "GET /repos/acme/app/issues/5",
            "POST /repos/acme/app/issues/5/comments"
        ]
    );
    let actor = format!("coordinator:{}", w.coordinator);
    let entry =
        |action: &str, detail: &str| [actor.as_str(), action, "acme", detail].map(str::to_owned);
    let created = entry("issue.created", &format!("{APP} app#41"));
    let commented = entry("issue.commented", &format!("{APP} app#5"));
    assert_eq!(w.audit(), [created, commented]);
    assert!(!format!("{:?}", w.audit()).contains(TOKEN));

    let asks = |w: &World, session: &str, args: &Value| {
        let answer = w.by(session, "create_issue", args).unwrap();
        answer["confirm"].is_object()
    };
    // Another repository of a project, and another coordinator, ask.
    for repository in ["shop", "web"] {
        let elsewhere = json!({"project":"shop","repository":repository,"title":"t","body":"b"});
        assert!(asks(&w, SESSION, &elsewhere), "{repository}");
    }
    let other = coordinator(&w.services, &w.db, "other", "session-2");
    assert!(asks(&w, "session-2", &filing("Broken")));
    // The orchestrator restarts: the approval is still there.
    (w.db, w.services) = open(w.dir.path());
    assert!(!asks(&w, SESSION, &filing("Another")));
    assert!(asks(&w, "session-2", &filing("Another")), "{other}");
    // A new session of the coordinator has none, and once it has its own the old one's is gone.
    in_session(&w.db, &w.coordinator, "session-3");
    assert!(asks(&w, "session-3", &filing("Another")));
    let mut allowed = filing("Another");
    allowed["allowed"] = json!(true);
    assert!(!asks(&w, "session-3", &allowed));
    in_session(&w.db, &w.coordinator, SESSION);
    // A draft never sent: one that was, with its answer unheard, asks for its own reason.
    assert!(asks(&w, SESSION, &filing("Never sent")));
}

#[test]
fn an_approval_for_a_comment_covers_a_filing() {
    let w = world();
    w.github.says(willing);
    w.allowed("comment_on_issue", &comment(5, "Me too"))
        .unwrap();
    assert_eq!(
        w.github.asked(),
        ["POST /repos/acme/app/issues/5/comments"],
        "the allowed comment is not read again"
    );
    let filed = w.call("create_issue", &filing("Broken")).unwrap();
    assert_eq!(filed["number"], 41);
}

#[test]
fn a_write_github_does_not_answer_is_unknown_and_the_same_draft_asks_again() {
    let mut w = world();
    for (tool, args, detail) in [
        ("create_issue", filing("Broken"), format!("{APP} app")),
        (
            "comment_on_issue",
            comment(5, "Me too"),
            format!("{APP} app#5"),
        ),
    ] {
        for silent in [None, Some((502, json!({"message":"Bad gateway"})))] {
            let answer = silent.clone();
            w.github.says(move |method, path, body| match method {
                "POST" => answer.clone(),
                _ => willing(method, path, body),
            });
            let before = w.audit().len();
            w.github.asked();
            let (code, message) = w.allowed(tool, &args).unwrap_err();
            assert_eq!(code, "issue_unknown", "{tool} {silent:?}: {message}");
            let posts = w.github.asked();
            let posts = posts.iter().filter(|r| r.starts_with("POST")).count();
            assert_eq!(posts, 1, "{tool}: not repeated");
            let entries = w.audit().split_off(before);
            assert_eq!(entries.len(), 1);
            assert_eq!(entries[0][1..], ["issue.unknown", "acme", &detail]);
        }
        w.github.says(willing);
        // Also once the orchestrator stopped in between.
        (w.db, w.services) = open(w.dir.path());
        let again = w.call(tool, &args).unwrap();
        assert!(again["confirm"].is_object(), "{tool}: {again}");
        let other = w.call("create_issue", &filing(tool)).unwrap();
        assert_eq!(other["number"], 41, "another draft is covered");
        w.allowed(tool, &args).unwrap();
        w.heard(tool, &args);
        let repeated = w.call(tool, &args).unwrap();
        assert!(repeated["confirm"].is_null(), "{tool}: answered since");
    }
}

#[test]
fn a_write_github_refuses_is_refused_with_its_reason_and_keeps_the_approval() {
    let w = world();
    for (status, words, code) in [
        (410, "Issues are disabled for this repo", "github_refused"),
        (403, "Resource not accessible", "github_refused"),
        (401, "Bad credentials", "github_refused"),
        (422, "Validation Failed", "github_refused"),
        (404, "Not Found", "github_refused"),
        (403, "API rate limit exceeded", "github_unavailable"),
    ] {
        w.github
            .says(move |_, _, _| Some((status, json!({ "message": words }))));
        let (refused, message) = w.allowed("create_issue", &filing("Broken")).unwrap_err();
        assert_eq!(refused, code, "{status}");
        assert!(message.contains(words), "{message}");
    }
    assert!(w.audit().is_empty(), "nothing was made");
    w.github.says(willing);
    let filed = w.call("create_issue", &filing("Broken")).unwrap();
    assert_eq!(filed["number"], 41, "approved, and answered each time");
}

/// #3060: a transferred issue is one of another repository, by another number: it is not read under the
/// old ones, and a user is not asked to allow a comment on it.
#[test]
fn an_issue_that_was_transferred_is_not_found_and_no_comment_is_asked_about() {
    let w = world();
    w.github.says(|_, path, _| {
        Some(match path {
            "/repos/acme/app/issues/5" => moved("/repositories/9/issues/5"),
            "/repos/acme/app" => (200, json!({ "id": 7 })),
            _ => (200, json!({"number": 5, "title": "Of another repository"})),
        })
    });
    let get = json!({"project":"app","number":5});
    for (tool, args) in [("get_issue", get), ("comment_on_issue", comment(5, "b"))] {
        assert_eq!(w.code(tool, &args), "not_found", "{tool}");
        let asked = ["GET /repos/acme/app/issues/5", "GET /repos/acme/app"];
        assert_eq!(w.github.asked(), asked, "{tool}");
    }
}

/// #3060: the issues of a renamed repository are read where it went; a write does not go there, and says
/// what to correct.
#[test]
fn a_write_to_a_renamed_repository_says_that_its_address_is_to_be_corrected() {
    let w = world();
    w.github.says(|method, path, body| {
        Some(match path.strip_prefix("/repos/acme/app") {
            Some(rest) => moved(&format!("/repositories/7{rest}")),
            None => willing(method, "/repos/acme/new/issues/5", body)?,
        })
    });
    let get = json!({"project":"app","number":5});
    assert_eq!(w.call("get_issue", &get).unwrap()["title"], "Broken door");
    w.github.asked();
    for (tool, args) in [
        ("create_issue", filing("Broken")),
        ("comment_on_issue", comment(5, "b")),
    ] {
        let (code, message) = w.allowed(tool, &args).unwrap_err();
        assert_eq!(code, "github_refused", "{tool}");
        assert!(
            message.contains("acme/app was renamed or transferred")
                && message.contains("Correct the repository's address"),
            "{tool}: {message}"
        );
        assert_eq!(w.github.asked().len(), 1, "{tool}");
    }
    assert!(w.audit().is_empty(), "nothing was made");
}

/// GitHub answered, but the answer never reached the daemon, which may have died since: only what
/// the daemon says that it has counts, and it may say itself that an answer was lost.
#[test]
fn a_write_whose_answer_the_daemon_never_had_asks_again() {
    let mut w = world();
    w.github.says(willing);
    w.allowed("create_issue", &filing("Broken")).unwrap();
    w.call("create_issue", &filing("Other")).unwrap();
    // Also once the orchestrator restarted.
    (w.db, w.services) = open(w.dir.path());
    w.github.asked();
    for title in ["Broken", "Other"] {
        let again = w.call("create_issue", &filing(title)).unwrap();
        assert!(again["confirm"].is_object(), "{title}: {again}");
    }
    assert_eq!(w.github.asked(), [""; 0], "nothing is written twice");

    w.allowed("create_issue", &filing("Other")).unwrap();
    w.github.asked();
    w.heard("create_issue", &filing("Other"));
    assert_eq!(w.github.asked(), [""; 0], "that it was heard is no write");
    let mut lost = filing("Other");
    lost["unanswered"] = json!(true);
    for args in [&lost, &filing("Other")] {
        let again = w.call("create_issue", args).unwrap();
        assert!(again["confirm"].is_object(), "{again}");
    }
}

/// The user saw this draft and did not allow it. That another was allowed since is no answer to it.
#[test]
fn a_draft_the_user_was_asked_about_needs_its_own_allow() {
    let mut w = world();
    w.github.says(willing);
    let asks = |w: &World, title: &str| {
        let answer = w.call("create_issue", &filing(title)).unwrap();
        answer["confirm"].is_object()
    };
    assert!(asks(&w, "Declined"));
    w.allowed("create_issue", &filing("Allowed")).unwrap();
    assert!(asks(&w, "Declined"));
    (w.db, w.services) = open(w.dir.path());
    assert!(asks(&w, "Declined"), "also after a restart");
    assert!(!asks(&w, "Never asked about"));
    w.allowed("create_issue", &filing("Declined")).unwrap();
    w.heard("create_issue", &filing("Declined"));
    assert!(!asks(&w, "Declined"), "allowed since");
}

/// R8, FR-005: whatever author the daemon knows for the directories around it, a coordinator's
/// session commits in its area as the runtime, on its first spawn and when it is resumed.
#[cfg(unix)]
#[tokio::test(flavor = "multi_thread")]
async fn a_session_in_a_state_area_has_the_runtimes_author_on_every_spawn() {
    use micold_core::sessions::terminal::LaunchMode;
    let _quiet = crate::support::children_quiet().await;
    crate::structured::fake_stream_cli();
    let data = tempfile::tempdir().unwrap();
    let state = Arc::new(micold_daemon::platform::state::DaemonState::new(
        micold_daemon::platform::catalog::Catalog::ephemeral(),
    ));
    state.set_pasted_data_dir(data.path().to_path_buf());
    let ada = micold_core::workspaces::project_registry::GitIdentity {
        name: "Ada".into(),
        email: "ada@example.com".into(),
    };
    state.remember_project_identity(data.path(), Some(&ada));
    let started = state
        .start_coordinator_session(
            "c-1",
            "Planner",
            micold_core::sessions::session::AiCli::ClaudeCode,
            false,
        )
        .unwrap();
    let area = micold_daemon::coordination::state_area::StateArea::at(data.path(), "c-1").unwrap();
    for mode in [LaunchMode::Fresh, LaunchMode::Resume] {
        state.start_session(started.session, mode).unwrap();
        let env = crate::workspace_access::started_in(&area.worktree()).await;
        for who in ["AUTHOR", "COMMITTER"] {
            let name = format!("GIT_{who}_NAME=micold coordinator runtime\n");
            let email = format!("GIT_{who}_EMAIL=coordinator-runtime@micold.invalid\n");
            assert!(env.contains(&name) && env.contains(&email), "{env}");
        }
        assert!(!env.contains("ada@example.com"), "{env}");
        let st = Arc::clone(&state);
        tokio::task::spawn_blocking(move || st.stop_session(started.session))
            .await
            .unwrap();
        std::fs::remove_file(area.worktree().join("env-record")).unwrap();
    }
}
