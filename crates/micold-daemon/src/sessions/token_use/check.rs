//! `micold-daemon token-use-check` (#3141, analysis.md §8): what the analysis makes of one
//! recorded conversation, as figures and names, never text.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use micold_core::sessions::token_use::context::Setup;
use micold_core::sessions::token_use::estimate::median_difference;
use micold_core::sessions::token_use::{analyze, in_order, Input, Kinds, State};
use serde_json::{json, Value};

use super::transcripts::{borrowed, inputs, subagents_dir, Files};

/// The figures of `kinds`, with their sum.
fn figures(kinds: &Kinds) -> Value {
    let mut all = serde_json::to_value(kinds).unwrap_or_default();
    all["total"] = kinds.total().into();
    all
}

fn add(to: &mut Kinds, more: &Kinds) {
    to.input += more.input;
    to.write_5m += more.write_5m;
    to.write_1h += more.write_1h;
    to.read += more.read;
    to.output += more.output;
}

/// The serialized name of a source or a part.
fn name(of: impl serde::Serialize) -> String {
    let value = serde_json::to_value(of).unwrap_or_default();
    value.as_str().unwrap_or_default().to_owned()
}

/// The totals, sources, parts and `median_difference` of `file` and its `subagents/`, or the
/// steps' sizes.
pub fn check(file: &Path, sizes: bool) -> std::io::Result<Value> {
    std::fs::metadata(file)?;
    let conversation = file.file_stem().unwrap_or_default().to_string_lossy();
    let mut files = Files::with(file.to_owned(), subagents_dir(file));
    let mut found = files.read();
    // The totals are those of the requests in the files: a `cost-state` counts the CLI's own
    // requests too, which no record of a file holds.
    for one in &mut found {
        one.lines.retain(|l| !l.contains("\"type\":\"cost-state\""));
    }
    let lines = borrowed(&found);
    let mut all = inputs(&found, &lines);
    all.push(Input::ProcessGone { at: i64::MAX });
    let mut state = State::new(&conversation, None, BTreeSet::new(), Setup::default(), true);
    let (mut requests, mut steps) = (Vec::new(), Vec::new());
    for input in in_order(false, all) {
        let out = analyze(&mut state, input);
        requests.extend(out.requests);
        steps.extend(out.steps);
    }
    if sizes {
        return Ok(json!({"v": 1, "steps": steps}));
    }
    let mut totals = Kinds::default();
    let (mut sources, mut parts) = (BTreeMap::new(), BTreeMap::new());
    for request in &requests {
        add(&mut totals, &request.kinds);
        for (owner, kinds) in &request.sources {
            add(sources.entry(name(owner.source)).or_default(), kinds);
            add(parts.entry(name(owner.part)).or_default(), kinds);
        }
    }
    let of = |map: BTreeMap<String, Kinds>| -> Value {
        map.iter()
            .map(|(k, v)| (k.clone(), figures(v)))
            .collect::<serde_json::Map<_, _>>()
            .into()
    };
    Ok(json!({
        "totals": figures(&totals),
        "sources": of(sources),
        "parts": of(parts),
        "median_difference": median_difference(&steps),
    }))
}

/// The `token-use-check` subcommand: the exit code.
pub fn main(args: &[std::ffi::OsString]) -> i32 {
    let sizes = args.iter().any(|a| a == "--sizes");
    let Some(file) = args.iter().find(|a| *a != "--sizes") else {
        eprintln!("usage: micold-daemon token-use-check <conversation.jsonl> [--sizes]");
        return 2;
    };
    match check(file.as_ref(), sizes) {
        Ok(out) => {
            println!("{out}");
            0
        }
        Err(e) => {
            eprintln!("micold-daemon: token-use-check: {e}");
            1
        }
    }
}
