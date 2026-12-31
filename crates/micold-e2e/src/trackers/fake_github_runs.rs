//! The workflow runs of the fake GitHub (#2905): `POST /__main_ci` sets those of a repository
//! (specs/2905-main-ci-event/contracts/events.md, *The fake GitHub*), and GitHub's `GET` requests for
//! runs, one run, the jobs of an attempt and the runs of one workflow answer from them.

use std::collections::BTreeMap;

use serde_json::{json, Value};

/// The scripted runs of all repositories.
#[derive(Debug, Default)]
pub struct Runs {
    /// The runs of each `owner/name`, as they were scripted.
    runs: BTreeMap<String, Vec<Value>>,
    /// The jobs of each attempt ever scripted, by repository, run and attempt.
    jobs: BTreeMap<(String, u64, u64), Value>,
}

impl Runs {
    /// No run at all.
    pub const fn new() -> Self {
        Self {
            runs: BTreeMap::new(),
            jobs: BTreeMap::new(),
        }
    }

    /// Sets the runs of `script["repo"]` to `script["runs"]`; the jobs of earlier attempts stay.
    /// `false` when it names no repository or no runs.
    pub fn script(&mut self, script: &Value) -> bool {
        let (Some(repo), Some(runs)) = (script["repo"].as_str(), script["runs"].as_array()) else {
            return false;
        };
        for run in runs {
            let attempt = run["attempt"].as_u64().unwrap_or(1);
            let id = run["id"].as_u64().unwrap_or_default();
            let jobs = run.get("jobs").cloned().unwrap_or_else(|| json!([]));
            self.jobs.insert((repo.to_owned(), id, attempt), jobs);
        }
        self.runs.insert(repo.to_owned(), runs.clone());
        true
    }

    /// The status and body for `GET target` (path and query); `None` when it asks for no runs.
    pub fn answer(&self, target: &str) -> Option<(u16, Value)> {
        let (path, query) = target.split_once('?').unwrap_or((target, ""));
        let mut parts = path.strip_prefix("/repos/")?.splitn(4, '/');
        let repo = format!("{}/{}", parts.next()?, parts.next()?);
        let rest = (parts.next()? == "actions").then(|| parts.next())??;
        let asked: Vec<&str> = rest.split('/').collect();
        let runs = self.runs.get(&repo).map_or(&[][..], Vec::as_slice);
        let missing = || (404, json!({"message": "Not Found"}));
        Some(match asked[..] {
            ["runs"] => (200, list(&repo, runs.iter(), query)),
            ["runs", id] => {
                let found = runs.iter().find(|r| r["id"].as_u64() == id.parse().ok());
                found.map_or_else(missing, |r| (200, rest_run(&repo, r)))
            }
            ["runs", id, "attempts", attempt, "jobs"] => {
                let key = (repo, id.parse().ok()?, attempt.parse().ok()?);
                let known = runs.iter().any(|r| r["id"].as_u64() == id.parse().ok());
                let jobs = self.jobs.get(&key).filter(|_| known);
                let jobs = jobs.and_then(Value::as_array);
                jobs.map_or_else(missing, |jobs| {
                    let rows: Vec<Value> = jobs.iter().map(rest_job).collect();
                    let shown = page(&rows, query);
                    (200, json!({"total_count": rows.len(), "jobs": shown}))
                })
            }
            ["workflows", id, "runs"] => {
                let of = runs
                    .iter()
                    .filter(|r| r["workflow_id"].as_u64() == id.parse().ok());
                (200, list(&repo, of, query))
            }
            _ => return None,
        })
    }
}

fn list<'a>(repo: &str, runs: impl Iterator<Item = &'a Value>, query: &str) -> Value {
    let wanted = |key: &str, run: &Value| {
        asked(query, key).is_none_or(|value| {
            // GitHub's `status` filter takes a conclusion too.
            run[key] == json!(value) || (key == "status" && run["conclusion"] == json!(value))
        })
    };
    let mut rows: Vec<&Value> = runs
        .filter(|r| {
            ["branch", "event", "status"]
                .iter()
                .all(|key| wanted(key, r))
        })
        .collect();
    let created = |r: &Value| {
        let at = r["created_at"].as_str().unwrap_or_default().to_owned();
        (at, r["id"].as_u64())
    };
    rows.sort_by_key(|r| std::cmp::Reverse(created(r)));
    let rows: Vec<Value> = rows.into_iter().map(|r| rest_run(repo, r)).collect();
    json!({"total_count": rows.len(), "workflow_runs": page(&rows, query)})
}

fn page(rows: &[Value], query: &str) -> Vec<Value> {
    let number = |key: &str, default: usize| {
        let value = asked(query, key).and_then(|v| v.parse().ok());
        value.unwrap_or(default)
    };
    let (size, page) = (number("per_page", 30), number("page", 1).max(1));
    let from = rows.iter().skip((page - 1) * size);
    from.take(size).cloned().collect()
}

/// A scripted run with the fields GitHub gives it.
fn rest_run(repo: &str, run: &Value) -> Value {
    let id = &run["id"];
    json!({"id": id, "name": run["name"], "workflow_id": run["workflow_id"],
        "run_number": run["number"], "run_attempt": run.get("attempt").unwrap_or(&json!(1)),
        "event": run["event"], "head_branch": run["branch"], "head_sha": run["sha"],
        "status": run["status"], "conclusion": run["conclusion"], "created_at": run["created_at"],
        "html_url": format!("https://github.com/{repo}/actions/runs/{id}")})
}

fn rest_job(job: &Value) -> Value {
    json!({"name": job["name"], "status": "completed", "conclusion": job["conclusion"]})
}

/// The value of `key` in `query`, percent-decoded.
pub(super) fn asked(query: &str, key: &str) -> Option<String> {
    let pairs = query.split('&').filter_map(|pair| pair.split_once('='));
    let (_, value) = pairs.into_iter().find(|(name, _)| *name == key)?;
    let mut bytes = Vec::new();
    let mut rest = value.as_bytes();
    while let [first, tail @ ..] = rest {
        let code = tail.get(..2).filter(|_| *first == b'%');
        let code = code.and_then(|hex| std::str::from_utf8(hex).ok());
        match code.and_then(|hex| u8::from_str_radix(hex, 16).ok()) {
            Some(byte) => {
                bytes.push(byte);
                rest = &tail[2..];
            }
            None => {
                bytes.push(*first);
                rest = tail;
            }
        }
    }
    String::from_utf8(bytes).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(id: u64, attempt: u64, status: &str, conclusion: Option<&str>, jobs: Value) -> Value {
        json!({"id": id, "attempt": attempt, "workflow_id": 7, "name": "CI", "number": id,
            "event": if id == 3 { "schedule" } else { "push" },
            "branch": if id == 4 { "feat/x" } else { "main" },
            "status": status, "conclusion": conclusion, "sha": format!("c{id}"),
            "created_at": format!("2026-12-28T09:0{id}:00Z"), "jobs": jobs})
    }

    fn ids(runs: &Runs, target: &str) -> Vec<u64> {
        let (status, body) = runs.answer(target).expect("a list");
        assert_eq!(status, 200, "{body}");
        let rows = body["workflow_runs"].as_array().expect("runs");
        rows.iter().filter_map(|r| r["id"].as_u64()).collect()
    }

    #[test]
    fn scripted_runs_are_listed_newest_first_with_the_filters() {
        let mut runs = Runs::new();
        assert!(!runs.script(&json!({"repo": "octo/repo"})));
        let failed = json!([{"name": "lint", "conclusion": "failure"}]);
        let all = json!([
            run(1, 1, "completed", Some("failure"), failed),
            run(2, 1, "in_progress", None, json!([])),
            run(3, 1, "completed", Some("success"), json!([])),
            run(4, 1, "completed", Some("success"), json!([])),
        ]);
        assert!(runs.script(&json!({"repo": "octo/repo", "runs": all})));
        let list = "/repos/octo/repo/actions/runs";
        assert_eq!(ids(&runs, list), [4, 3, 2, 1]);
        assert_eq!(ids(&runs, &format!("{list}?branch=main")), [3, 2, 1]);
        assert_eq!(ids(&runs, &format!("{list}?branch=feat%2Fx")), [4]);
        assert_eq!(ids(&runs, &format!("{list}?status=in_progress")), [2]);
        assert_eq!(ids(&runs, &format!("{list}?status=failure")), [1]);
        assert_eq!(ids(&runs, &format!("{list}?event=schedule")), [3]);
        assert_eq!(ids(&runs, &format!("{list}?per_page=3&page=2")), [1]);
        assert_eq!(ids(&runs, "/repos/octo/other/actions/runs"), [0; 0]);
        let of = "/repos/octo/repo/actions/workflows";
        assert_eq!(
            ids(&runs, &format!("{of}/7/runs?event=push&per_page=1")),
            [4]
        );
        assert_eq!(ids(&runs, &format!("{of}/8/runs")), [0; 0]);
        let (_, one) = runs.answer(&format!("{list}/1")).expect("a run");
        assert_eq!(
            (&one["head_sha"], &one["run_attempt"]),
            (&json!("c1"), &json!(1))
        );
        assert_eq!(runs.answer(&format!("{list}/9")).map(|(s, _)| s), Some(404));
        assert_eq!(runs.answer("/repos/octo/repo/pulls"), None);
        assert_eq!(runs.answer("/repos/octo/repo"), None);
    }

    #[test]
    fn a_run_with_a_higher_attempt_keeps_the_jobs_of_its_earlier_ones() {
        let mut runs = Runs::new();
        let jobs =
            |c: &str| json!([{"name": "lint", "conclusion": c}, {"name": "e2e", "conclusion": c}]);
        for (attempt, how) in [(1, "failure"), (2, "success")] {
            let again = run(1, attempt, "completed", Some(how), jobs(how));
            runs.script(&json!({"repo": "octo/repo", "runs": [again]}));
        }
        let of = |attempt: u8, query: &str| {
            let path = format!("/repos/octo/repo/actions/runs/1/attempts/{attempt}/jobs{query}");
            runs.answer(&path).expect("jobs")
        };
        let (_, first) = of(1, "?per_page=1&page=2");
        assert_eq!(first["total_count"], 2);
        assert_eq!(first["jobs"][0]["name"], "e2e");
        assert_eq!(first["jobs"][0]["conclusion"], "failure");
        assert_eq!(of(2, "").1["jobs"][0]["conclusion"], "success");
        assert_eq!(of(3, "").0, 404);
    }
}
