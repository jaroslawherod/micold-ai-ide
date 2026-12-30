//! `gh` on both daemons of the suite reaches the fake GitHub: see [`micold_e2e::trackers::gh`].

use micold_e2e::fleet::cluster::Cluster;

use crate::support::DAEMONS;

pub(crate) fn reaches_the_fake(cluster: &Cluster) {
    for daemon in *DAEMONS {
        micold_e2e::trackers::gh::reaches_the_fake(cluster, daemon);
    }
}
