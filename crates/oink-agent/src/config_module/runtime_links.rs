//! Policy changes are local to this roster member. Do not trust a third
//! party's report for this device's own edges, addresses or policy.
use super::*;
use crate::api::{LinkPolicy, LinkTopology, NetworkEdge, NetworkPath, PeerRoutes};
use oink_network::link::LinkState;
use std::net::SocketAddrV4;

impl Owner {
    pub(crate) fn link_topology(&self) -> ApiResult<LinkTopology> {
        let local = self.identity.id();
        let table = self.links.links();
        let policies = self.links.policies();
        let states = self.links.line_states();
        let mut view = LinkTopology::default();
        for member in self.state.roster().members().filter(|m| m.device != local) {
            let peer = member.device;
            let current = table.by_peer(peer).filter(|l| l.state == LinkState::Ready);
            let via = current.and_then(|l| match l.path {
                LinkPath::Direct => None,
                LinkPath::Relayed { via } => Some(via.into()),
            });
            view.peers.insert(
                peer.into(),
                PeerRoutes {
                    policy: policies.get(peer).clone(),
                    addresses: self.member_candidates(peer),
                    current: current.and_then(|l| l.remote_address),
                    via,
                    status: states
                        .iter()
                        .filter_map(|(&(p, a), &state)| (p == peer).then_some((a, state)))
                        .collect(),
                },
            );
            if let Some(link) = current {
                let (from, to) = if link.direction == Direction::Outbound {
                    (local, peer)
                } else {
                    (peer, local)
                };
                view.edges.push(NetworkEdge {
                    from: from.into(),
                    to: to.into(),
                    directed: true,
                    via,
                    path: if via.is_some() {
                        NetworkPath::Relayed
                    } else {
                        NetworkPath::Direct
                    },
                    rtt: link.rtt.map(|d| d.as_millis().min(u64::MAX as u128) as u64),
                });
            }
        }
        // Require two current, mutually confirming observations. Old peers
        // can report an edge without reporting which side initiated it.
        let mut remote = BTreeMap::new();
        for (&observer, facts) in &self.facts {
            if observer == local || !view.peers.contains_key(&observer.into()) || !table.ready(observer) {
                continue;
            }
            for fact in facts.links().map_err(internal)?.0 {
                let other = wire::read_device(&fact.peer().map_err(internal)?).map_err(internal)?;
                if other == local || other == observer || !table.ready(other) || !view.peers.contains_key(&other.into())
                {
                    continue;
                }
                let path = match fact.path().map_err(internal)? {
                    dto::FactPath::Direct => NetworkPath::Direct,
                    dto::FactPath::Relayed => NetworkPath::Relayed,
                    _ => continue,
                };
                let via = fact
                    .next_hop()
                    .map_err(internal)?
                    .as_ref()
                    .map(wire::read_device)
                    .transpose()
                    .map_err(internal)?;
                let outbound = fact
                    .raw()
                    .get(&super::super::facts::OUTBOUND)
                    .map(bool::read)
                    .transpose()
                    .map_err(internal)?;
                let rtt = fact.rtt_us().map_err(internal)?.map(|us| us / 1000);
                remote.insert((observer, other), (path, via, outbound, rtt));
            }
        }
        for (&(a, b), &(path, via, ab, rtt)) in &remote {
            if a >= b {
                continue;
            }
            let Some(&(other_path, other_via, ba, other_rtt)) = remote.get(&(b, a)) else {
                continue;
            };
            if path != other_path || via != other_via {
                continue;
            }
            let outbound = match (ab, ba) {
                (Some(x), Some(y)) if x == y => None,
                (x, y) => x.or_else(|| y.map(|v| !v)),
            };
            let (from, to) = if outbound == Some(false) { (b, a) } else { (a, b) };
            view.edges.push(NetworkEdge {
                from: from.into(),
                to: to.into(),
                path,
                via: via.map(Into::into),
                rtt: rtt.or(other_rtt),
                directed: outbound.is_some(),
            });
        }
        Ok(view)
    }

    pub(crate) fn set_link_policy(&mut self, device: DeviceId, policy: LinkPolicy) -> ApiResult<()> {
        let local = self.identity.id();
        if local == device
            || !self.state.roster().contains(device)
            || policy.relay().is_some_and(|r| !self.state.roster().contains(r))
        {
            return Err(ApiError::NotMember);
        }
        let policies = self.links.policies();
        let next = policies
            .updated(local, device, policy.clone())
            .map_err(|e| ApiError::InvalidArgument { message: e.to_string() })?;
        if *policies == next {
            return Ok(());
        }
        next.save(&self.data_dir).map_err(|error| {
            tracing::warn!(%error,"link policy write failed");
            ApiError::PersistenceFailed
        })?;
        self.links
            .apply_policy(device, policy)
            .map_err(|e| ApiError::Unavailable { message: e.to_string() })?;
        let dial = self.dials.entry(device).or_default();
        dial.reset(Instant::now());
        dial.requested = true;
        self.tick();
        Ok(())
    }
    pub(crate) fn switch_link_line(&self, device: DeviceId, endpoint: SocketAddrV4) -> ApiResult<()> {
        if device == self.identity.id() || !self.state.roster().contains(device) {
            return Err(ApiError::NotMember);
        }
        if !self
            .links
            .switch_line(device, endpoint.into())
            .map_err(|e| ApiError::Unavailable { message: e.to_string() })?
        {
            return Err(ApiError::InvalidState {
                message: "line not available for recovery".into(),
            });
        }
        Ok(())
    }
}
