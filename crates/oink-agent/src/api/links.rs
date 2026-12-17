use super::DeviceKey;
use oink_network::link::LineState;
pub use oink_network::link::LinkPolicy;
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, net::SocketAddr};

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct LinkTopology {
    pub peers: BTreeMap<DeviceKey, PeerRoutes>,
    pub edges: Vec<NetworkEdge>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PeerRoutes {
    pub policy: LinkPolicy,
    pub addresses: Vec<SocketAddr>,
    pub current: Option<SocketAddr>,
    pub via: Option<DeviceKey>,
    pub status: BTreeMap<SocketAddr, LineState>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NetworkPath {
    Direct,
    Relayed,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct NetworkEdge {
    pub from: DeviceKey,
    pub to: DeviceKey,
    pub directed: bool,
    pub rtt: Option<u64>,
    pub path: NetworkPath,
    pub via: Option<DeviceKey>,
}
