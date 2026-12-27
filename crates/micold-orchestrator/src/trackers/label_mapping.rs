//! Which issue label means which branch type on a daemon (#2061 M5c2): read it, or replace it.

use micold_core::platform::protocol::messages::{ClientMsg, OperationResult};
use micold_core::trackers::issue_types::LabelTypeEntry;

use crate::fleet::ask::{no_answer, DaemonAsk};
use crate::fleet::directory::{ApiError, REQ};

/// `daemon`'s label mapping, after replacing it with `entries` when given.
pub(crate) async fn run<H: DaemonAsk>(
    host: &H,
    daemon: &str,
    entries: Option<Vec<LabelTypeEntry>>,
) -> Result<Vec<LabelTypeEntry>, ApiError> {
    let (mut link, _) = host.open(daemon).await?;
    let ask = match entries {
        None => ClientMsg::LabelMappingGet { req: REQ },
        Some(entries) => ClientMsg::LabelMappingSet { req: REQ, entries },
    };
    match host.ask_slow(&mut link, &ask).await? {
        OperationResult::LabelMapping { entries } => Ok(entries),
        _ => Err(no_answer("label mapping")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fleet::ask::fixtures::Scripted;

    #[tokio::test]
    async fn a_read_changes_nothing_and_an_empty_mapping_is_a_change() {
        let host = Scripted::new(|_| Ok(OperationResult::LabelMapping { entries: vec![] }));
        run(&host, "d", None).await.unwrap();
        run(&host, "d", Some(Vec::new())).await.unwrap();
        let asked = host.asked();
        assert!(matches!(asked[0], ClientMsg::LabelMappingGet { .. }));
        assert!(
            matches!(&asked[1], ClientMsg::LabelMappingSet { entries, .. } if entries.is_empty())
        );
    }
}
