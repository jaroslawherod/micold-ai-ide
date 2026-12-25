//! The daemon's `settings` integration tests, linked as one test binary (#1175): one module per former test file.
#[path = "../support/attention.rs"]
mod attention;
use attention::conn; // attention.rs loads support/conn.rs once

mod catalog_adoption;
mod github_issues_setting;
mod jira_base_url_setting;
mod jira_setting;
mod pane_layout_store;
mod pr_status_setting;
mod settings_default_prompt_template;
mod settings_service_write_refuses_failed_read;
