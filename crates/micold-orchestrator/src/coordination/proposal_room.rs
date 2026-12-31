//! Whether the cluster has room now for the larger size of an open proposal (#3079 FR-018 to
//! FR-022): read when the user looks at the proposal, and stored nowhere.

use std::sync::Arc;

use micold_core::platform::client_api::messages::ServerBody;

use crate::coordination::service::CoordinationService;
use crate::fleet::directory::ApiError;

/// `get_proposal_room`.
pub(crate) async fn read(
    coordination: Arc<CoordinationService>,
    id: String,
) -> Result<ServerBody, ApiError> {
    let _ = (coordination, id);
    Err(ApiError::refused("not_built", ""))
}
