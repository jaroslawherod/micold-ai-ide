//! What GitHub's answer says about a project's token (#2816 T016, FR-012, research R2).

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use micold_core::access::scoped_credential::SecretToken;
use micold_core::access::worker_access::{ItemState, RepositoryAccess, TokenReason};
use micold_core::trackers::github::GithubRepo;
use micold_daemon::trackers::github_http::HttpGh;
use micold_daemon::trackers::github_http::{GhRest, NoAnswer};
use micold_orchestrator::access::project_access::{ask_all, chosen, Ask};
use micold_orchestrator::trackers::tokens::ChosenToken;
use serde_json::{json, Value};

/// GitHub answering every request alike, after `wait`; it counts them.
struct Answers {
    answer: Result<(u16, Value), NoAnswer>,
    wait: Duration,
    asked: Arc<AtomicUsize>,
}

impl GhRest for Answers {
    fn send(
        &self,
        method: &str,
        path: &str,
        body: Option<&Value>,
    ) -> Result<(u16, Value), NoAnswer> {
        assert_eq!((method, path, body), ("GET", "repos/o/api", None));
        self.asked.fetch_add(1, Ordering::SeqCst);
        std::thread::sleep(self.wait);
        self.answer.clone()
    }
}

fn ask(label: &str, answer: Result<(u16, Value), NoAnswer>, wait: Duration) -> Ask {
    Ask {
        label: label.to_owned(),
        repo: GithubRepo::from_remote_url("https://github.com/o/api").unwrap(),
        token: "org".to_owned(),
        gh: Box::new(Answers {
            answer,
            wait,
            asked: Arc::default(),
        }),
    }
}

#[test]
fn githubs_answer_is_present_missing_or_no_verdict() {
    let push = |may: bool| json!({"permissions": {"push": may}});
    let limited = json!({"message": "API rate limit exceeded for user"});
    let missing = |reason| RepositoryAccess::missing("api", reason, vec!["org".to_owned()]);
    let unknown = RepositoryAccess::not_verified("api");
    for (answer, want) in [
        (Ok((200, push(true))), RepositoryAccess::present("api")),
        (Ok((200, push(false))), missing(TokenReason::CannotPush)),
        (Ok((401, json!({}))), missing(TokenReason::Rejected)),
        (Ok((403, json!({}))), missing(TokenReason::CannotPush)),
        (Ok((404, json!({}))), missing(TokenReason::CannotPush)),
        (Ok((410, json!({}))), missing(TokenReason::CannotPush)),
        (Ok((403, limited)), unknown.clone()),
        (Ok((429, json!({}))), unknown.clone()),
        (Ok((500, json!({}))), unknown.clone()),
        (Ok((200, json!({}))), unknown.clone()),
        (Err(NoAnswer), unknown),
    ] {
        let said = format!("{answer:?}");
        let got = ask_all(
            vec![ask("api", answer, Duration::ZERO)],
            Duration::from_secs(20),
        );
        assert_eq!(got, [want], "{said}");
    }
}

#[test]
fn repositories_are_asked_at_once_under_one_limit_and_none_is_remembered() {
    let yes = || Ok((200, json!({"permissions": {"push": true}})));
    let slow = Duration::from_secs(60);
    let started = Instant::now();
    let got = ask_all(
        vec![
            ask("stuck", yes(), slow),
            ask("quick", yes(), Duration::ZERO),
            ask("stuck too", yes(), slow),
        ],
        Duration::from_secs(2),
    );
    assert!(started.elapsed() < Duration::from_secs(30));
    let states: Vec<ItemState> = got.iter().map(|r| r.token).collect();
    assert_eq!(
        states,
        [
            ItemState::NotVerified,
            ItemState::Present,
            ItemState::NotVerified
        ]
    );

    let asked = Arc::new(AtomicUsize::new(0));
    for _ in 0..2 {
        let mut one = ask("api", yes(), Duration::ZERO);
        one.gh = Box::new(Answers {
            answer: yes(),
            wait: Duration::ZERO,
            asked: Arc::clone(&asked),
        });
        ask_all(vec![one], Duration::from_secs(20));
    }
    assert_eq!(asked.load(Ordering::SeqCst), 2);
}

/// GitHub that takes the connection and never answers holds a start no longer than the limit.
#[test]
fn a_github_that_accepts_the_connection_and_never_answers_is_not_verified() {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let (heard, took) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let held: Vec<_> = listener
            .incoming()
            .inspect(|_| heard.send(()).unwrap())
            .collect();
        drop(held);
    });
    let mut one = ask("api", Err(NoAnswer), Duration::ZERO);
    one.gh = Box::new(HttpGh::new(&base, SecretToken::new("t")));
    let started = Instant::now();
    let got = ask_all(vec![one], Duration::from_secs(2));
    assert_eq!(got, [RepositoryAccess::not_verified("api")]);
    assert!(
        started.elapsed() >= Duration::from_secs(2),
        "it was not held"
    );
    assert!(started.elapsed() < Duration::from_secs(20));
    took.try_recv().expect("the connection was accepted");
}

#[test]
fn a_token_that_cannot_be_chosen_is_missing_without_asking_github() {
    let reason = |token| {
        let missing = chosen("api", token).unwrap_err();
        let gap = missing.gap.unwrap();
        (gap.reason, gap.names)
    };
    assert_eq!(reason(ChosenToken::None), (TokenReason::None, vec![]));
    let unsaved = ChosenToken::Unsaved { name: "org".into() };
    assert_eq!(reason(unsaved), (TokenReason::Unsaved, vec!["org".into()]));
    let two = vec!["a".to_owned(), "b".to_owned()];
    assert_eq!(
        reason(ChosenToken::Ambiguous(two.clone())),
        (TokenReason::Ambiguous, two)
    );
}
