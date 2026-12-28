//! The stand-in for the Anthropic messages API (#3060; tests only, never in a release image). The server is
//! `micold_e2e::sessions::fake_model`; see its documentation for the script and the record.
//!
//!   micold-fake-model --script <rules.json> --record <requests.jsonl> [--listen 127.0.0.1:8090]

use std::fs::File;
use std::net::TcpListener;

use micold_e2e::sessions::fake_model::FakeModel;

fn main() {
    let mut listen = "127.0.0.1:8090".to_owned();
    let mut script = None;
    let mut record = None;
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        let value = args.next();
        let value = value.unwrap_or_else(|| panic!("{arg} needs a value"));
        match arg.as_str() {
            "--listen" => listen = value,
            "--script" => script = Some(value),
            "--record" => record = Some(value),
            other => panic!("unknown argument {other}"),
        }
    }
    let script = script.expect("--script is needed");
    let record = record.expect("--record is needed");
    let text = std::fs::read_to_string(&script).unwrap_or_else(|e| panic!("read {script}: {e}"));
    let rules = serde_json::from_str(&text).unwrap_or_else(|e| panic!("{script}: {e}"));
    let file = File::create(&record).unwrap_or_else(|e| panic!("create {record}: {e}"));
    let listener = TcpListener::bind(&listen).unwrap_or_else(|e| panic!("bind {listen}: {e}"));
    eprintln!("fake-model: listening on {listen}, script {script}");
    FakeModel::new(rules, file).accept_loop(&listener);
}
