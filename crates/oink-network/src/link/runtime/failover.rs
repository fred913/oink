//! Standbys stop at authenticated QUIC. No Oink streams, pairing or input
//! until promotion. This also works with peers that only speak the original
//! bootstrap: renew before their ten-second wait for the first offer expires.
use super::*;
use std::{collections::BTreeMap, net::SocketAddrV4};

pub(super) const LINE_BUDGET: Duration = Duration::from_secs(1);
const RENEW: Duration = Duration::from_secs(6);
const EXPIRE: Duration = Duration::from_secs(8);

struct Warm {
    connection: quinn::Connection,
    expires: Instant,
}
impl Warm {
    fn usable(&self, address: SocketAddr, now: Instant) -> bool {
        now < self.expires && self.connection.close_reason().is_none() && self.connection.remote_address() == address
    }
}
struct Check {
    future: Connecting,
    deadline: Instant,
}
struct Line {
    state: LineState,
    next: Instant,
    since: Option<Instant>,
    warm: Option<Warm>,
    check: Option<Check>,
    manual: bool,
}
impl Line {
    fn new(now: Instant) -> Self {
        Self {
            state: LineState::Probing,
            next: now,
            since: None,
            warm: None,
            check: None,
            manual: false,
        }
    }
    fn failed(&mut self, reason: LineState) {
        self.state = reason;
        self.since = None;
        self.warm = None;
        self.manual = false;
    }
}
#[derive(Default)]
pub(super) struct Routes {
    // A Ready relay ranks after every configured direct endpoint.
    active: Option<(LinkId, Option<SocketAddr>)>,
    pub(super) previous: Option<Previous>,
    avoid: Option<SocketAddr>,
    prefer: Option<SocketAddr>,
    lines: BTreeMap<SocketAddr, Line>,
}
impl Routes {
    pub(super) fn deadline(&self, core: &Core) -> Option<Instant> {
        if let Some((id, _)) = self.active
            && core.links.get(&id).is_none_or(|l| l.frozen())
        {
            return None;
        }
        self.lines
            .values()
            .filter_map(|l| {
                if self.active.is_some() {
                    Some(l.check.as_ref().map_or(l.next, |c| c.deadline))
                } else {
                    l.warm.as_ref().map(|w| w.expires)
                }
            })
            .min()
    }
    pub(super) fn states(&self, peer: DeviceId) -> impl Iterator<Item = ((DeviceId, SocketAddr), LineState)> + '_ {
        self.lines
            .iter()
            .map(move |(&address, line)| ((peer, address), line.state))
    }
    pub(super) fn pending(&self) -> usize {
        self.lines.values().filter(|l| l.check.is_some()).count()
    }
    pub(super) fn request(&mut self, address: SocketAddr) -> bool {
        if self.active.is_none() || self.lines.values().any(|l| l.manual || l.state == LineState::Switching) {
            return false;
        }
        let Some(line) = self.lines.get_mut(&address) else {
            return false;
        };
        if line.state != LineState::Recovered {
            return false;
        }
        line.manual = true;
        line.next = Instant::now();
        true
    }
    pub(super) fn lost(&mut self, id: LinkId, reason: LinkLost) {
        let Some((active, current)) = self.active else { return };
        if active != id {
            return;
        }
        self.active = None;
        self.avoid = current;
        if matches!(reason, LinkLost::Stopped | LinkLost::Local(_)) {
            *self = Self::default();
        } else {
            // The config owner alone decides whether/when to redial. Keep
            // only bounded, already-connected spares for its next attempt.
            self.lines.retain(|_, line| {
                line.check = None;
                line.manual = false;
                line.warm.is_some()
            });
        }
    }
    pub(super) fn order(&mut self, addresses: &mut [SocketAddr]) {
        let first = self.prefer.take();
        let last = self.avoid.take();
        let now = Instant::now();
        // Prefer authenticated spares over another timeout on a dead primary.
        // Sample each live connection once and preserve order within a rank.
        addresses.sort_by_cached_key(|&a| {
            if Some(a) == first {
                0
            } else if Some(a) == last {
                3
            } else if self
                .lines
                .get(&a)
                .and_then(|l| l.warm.as_ref())
                .is_some_and(|w| w.usable(a, now))
            {
                1
            } else {
                2
            }
        });
    }
    pub(super) fn take(&mut self, address: SocketAddr, now: Instant) -> Option<quinn::Connection> {
        let warm = self.lines.get_mut(&address)?.warm.take()?;
        warm.usable(address, now).then_some(warm.connection)
    }
    fn ready(&mut self, id: LinkId, current: Option<SocketAddr>, endpoints: &[SocketAddrV4], hot: bool, now: Instant) {
        self.active = Some((id, current));
        self.avoid = None;
        self.prefer = None;
        let is_current = |a: &SocketAddrV4| Some(SocketAddr::V4(*a)) == current;
        let rank = endpoints.iter().position(is_current).unwrap_or(endpoints.len());
        self.lines.retain(|addr, _| {
            endpoints
                .iter()
                .enumerate()
                .any(|(i, a)| SocketAddr::V4(*a) == *addr && i != rank && (i < rank || hot))
        });
        for (i, &address) in endpoints.iter().enumerate() {
            if i != rank && (hot || i < rank) {
                let line = self.lines.entry(address.into()).or_insert_with(|| Line::new(now));
                line.since = None;
                line.manual = false;
                line.next = now;
            }
        }
    }
}
impl Network {
    pub(super) fn watch_routes(&mut self, id: LinkId) {
        let Some(link) = self.core.links.get(&id) else { return };
        let peer = link.peer.device_id;
        let LinkPolicy::Failover {
            endpoints, hot_standby, ..
        } = self.core.policies.get(peer)
        else {
            return;
        };
        let current = if link.path() == LinkPath::Direct {
            let Some(physical) = self.physical_for(id).and_then(|uid| self.physical.get(&uid)) else {
                return;
            };
            Some(physical.connection.remote_address())
        } else {
            None
        };
        let routes = self.routes.entry(peer).or_default();
        routes.previous = Some(if current.is_some() {
            Previous::Direct(link.hop.connection_id)
        } else {
            Previous::Relay(link.wire.path_id)
        });
        routes.ready(id, current, endpoints, *hot_standby, Instant::now());
    }

    pub(super) fn apply_policy(&mut self, peer: DeviceId, policy: LinkPolicy) {
        if self.core.policies.get(peer) == &policy {
            return;
        }
        let policies = self
            .core
            .policies
            .updated(self.core.boot.device_id, peer, policy.clone())
            .expect("validated before dispatch");
        let ready = self.core.peer_link(peer).filter(|id| {
            let link = &self.core.links[id];
            link.state == LinkState::Ready
                && !link.frozen()
                && match link.path() {
                    LinkPath::Direct => self
                        .physical_for(*id)
                        .and_then(|uid| self.physical.get(&uid))
                        .is_some_and(|p| policy.accepts(p.connection.remote_address())),
                    LinkPath::Relayed { via } => policy.accepts_relay(via),
                }
        });
        self.routes.remove(&peer);
        self.core.replace_policy(peer, policies, ready.is_some());
        self.effects();
        let keep = ready.and_then(|id| self.physical_for(id));
        let stale: Vec<_> = self
            .physical
            .iter()
            .filter(|(uid, p)| p.peer == peer && Some(**uid) != keep)
            .map(|(&uid, _)| uid)
            .collect();
        for uid in stale {
            self.remove_physical(uid);
        }
        if let Some(id) = ready {
            self.watch_routes(id);
        }
        self.shared.policies.store(Arc::new(self.core.policies.clone()));
        self.publish();
    }

    pub(super) fn poll_routes(&mut self, now: Instant, cx: &mut Context<'_>, mut active: usize) -> bool {
        if self.routes.is_empty() {
            return false;
        }
        let mut progress = false;
        let mut promote = None;
        for (&peer, routes) in &mut self.routes {
            let Some((id, current)) = routes.active else {
                routes
                    .lines
                    .retain(|&addr, line| line.warm.as_ref().is_some_and(|w| w.usable(addr, now)));
                continue;
            };
            let Some(link) = self.core.links.get(&id) else { continue };
            if link.frozen() {
                continue;
            }
            let LinkPolicy::Failover {
                endpoints,
                hot_standby,
                probe_seconds,
                failback_seconds,
                ..
            } = self.core.policies.get(peer)
            else {
                continue;
            };
            let rank = endpoints
                .iter()
                .position(|&a| Some(SocketAddr::V4(a)) == current)
                .unwrap_or(endpoints.len());
            let period = Duration::from_secs(u64::from(*probe_seconds));
            // Manual returns are considered first. Automatic returns use the
            // first stable higher-priority line, never a lower one.
            let requested = routes.lines.iter().find(|(_, l)| l.manual).map(|(&a, _)| a);
            for (i, &addr) in endpoints.iter().enumerate() {
                let address = SocketAddr::V4(addr);
                let Some(line) = routes.lines.get_mut(&address) else {
                    continue;
                };
                if line.warm.as_ref().is_some_and(|w| !w.usable(address, now)) {
                    line.failed(LineState::Unreachable);
                    line.next = now;
                }
                if let Some(check) = &mut line.check {
                    let result = if now >= check.deadline {
                        None
                    } else {
                        match check.future.as_mut().poll(cx) {
                            Poll::Pending => continue,
                            Poll::Ready(r) => r.ok(),
                        }
                    };
                    progress = true;
                    active -= 1;
                    line.check = None;
                    line.next = now + period;
                    let Some(connection) = result else {
                        line.failed(LineState::Unreachable);
                        continue;
                    };
                    if tls_peer(&connection) != Some(peer) || connection.remote_address() != address {
                        connection.close(0u32.into(), b"standby identity rejected");
                        line.failed(LineState::IdentityMismatch);
                        continue;
                    }
                    let since = *line.since.get_or_insert(now);
                    let stable_at = failback_seconds.map(|s| since + Duration::from_secs(u64::from(s)));
                    let auto = stable_at.is_some_and(|at| now >= at);
                    let switch = i < rank && requested.map_or(auto, |a| a == address);
                    // Confirm stability at the configured deadline even when
                    // the full probe interval would make the return much later.
                    if i < rank
                        && let Some(at) = stable_at.filter(|at| *at > now)
                    {
                        line.next = line.next.min(at);
                    }
                    line.state = if i < rank {
                        LineState::Recovered
                    } else {
                        LineState::Standby
                    };
                    if *hot_standby || switch {
                        line.warm = Some(Warm {
                            connection,
                            expires: now + EXPIRE,
                        });
                        line.next = if i < rank {
                            line.next.min(now + RENEW)
                        } else {
                            now + RENEW
                        };
                    } else {
                        connection.close(0u32.into(), b"recovery check complete");
                    }
                    if switch {
                        line.state = LineState::Switching;
                        line.manual = false;
                        promote = Some((peer, id, address, current.is_none()));
                        break;
                    }
                } else if now >= line.next {
                    if line.state == LineState::Switching
                        && self.physical.values().any(|p| p.outbound && p.peer == peer)
                    {
                        line.next = now + period;
                        continue;
                    }
                    // Reserve at least half the global dial capacity for
                    // real links. Do not spin if ordinary dials fill the pool.
                    if active >= MAX_DIALS / 2 {
                        line.next = now + Duration::from_millis(100);
                        continue;
                    }
                    match self.endpoint.connect(address, crate::tls::SERVER_NAME) {
                        Ok(connecting) => {
                            line.check = Some(Check {
                                // QUIC can finish the client's TLS handshake before
                                // the server checks our source address. Observe an
                                // immediate policy rejection before declaring recovery.
                                future: Box::pin(async move {
                                    let conn = connecting.await?;
                                    let grace =
                                        (2 * conn.rtt()).clamp(Duration::from_millis(40), Duration::from_millis(250));
                                    match tokio::time::timeout(grace, conn.closed()).await {
                                        Ok(reason) => Err(reason),
                                        Err(_) => Ok(conn),
                                    }
                                }),
                                deadline: now + LINE_BUDGET,
                            });
                            active += 1;
                            progress = true;
                        }
                        Err(_) => {
                            line.failed(LineState::Unreachable);
                            line.next = now + period;
                        }
                    }
                }
            }
            if promote.is_some() {
                break;
            }
        }
        if let Some((peer, id, address, relay)) = promote {
            tracing::info!(%peer,%address,relay,"higher priority line recovered");
            if relay {
                // A relayed link already supports lossless drain and cutover.
                if let Some(conn) = self.routes.get_mut(&peer).and_then(|r| r.take(address, now)) {
                    self.established(
                        conn,
                        Some(peer),
                        Some(ConnectionId {
                            initiator_boot: self.core.boot,
                            random: rand::random(),
                        }),
                        None,
                    );
                }
            } else {
                self.routes.get_mut(&peer).expect("active policy").prefer = Some(address);
                self.core.lose(id, LinkLost::ConnectionLost);
            }
        }
        progress
    }
}
