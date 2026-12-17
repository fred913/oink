//! Device-local rules. Only the config owner writes the file; the network
//! thread receives a validated snapshot and never performs file I/O.
use anyhow::{Context, ensure};
use oink_foundation::{DeviceId, storage};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    io,
    net::{SocketAddr, SocketAddrV4},
    path::Path,
};

const FILE: &str = "link-policies.json";
pub const MAX_LINES: usize = 8;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LinkPolicies(BTreeMap<DeviceId, LinkPolicy>);

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "mode", rename_all = "snake_case", deny_unknown_fields)]
pub enum LinkPolicy {
    #[default]
    Default,
    Single {
        endpoint: SocketAddrV4,
    },
    Failover {
        endpoints: Vec<SocketAddrV4>,
        hot_standby: bool,
        probe_seconds: u16,
        /// None retains the backup until failure or an explicit request.
        failback_seconds: Option<u16>,
        #[serde(default, with = "relay_id")]
        relay: Option<DeviceId>,
    },
}

#[derive(Serialize, Deserialize)]
struct Entry {
    peer: String,
    #[serde(flatten)]
    policy: LinkPolicy,
}

fn device(s: &str) -> anyhow::Result<DeviceId> {
    ensure!(
        s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit()),
        "expected a 64-digit hexadecimal device ID"
    );
    let mut bytes = [0; 32];
    for (i, byte) in bytes.iter_mut().enumerate() {
        *byte = u8::from_str_radix(&s[2 * i..2 * i + 2], 16)?;
    }
    Ok(DeviceId(bytes))
}

mod relay_id {
    use super::*;
    pub fn serialize<S: serde::Serializer>(id: &Option<DeviceId>, s: S) -> Result<S::Ok, S::Error> {
        id.map(|d| d.to_hex()).serialize(s)
    }
    pub fn deserialize<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<DeviceId>, D::Error> {
        Option::<String>::deserialize(d)?
            .as_deref()
            .map(device)
            .transpose()
            .map_err(serde::de::Error::custom)
    }
}

impl LinkPolicy {
    pub(super) fn heartbeat(&self) -> (std::time::Duration, std::time::Duration) {
        use std::time::Duration;
        if matches!(self, Self::Failover { hot_standby: true, .. }) {
            (Duration::from_millis(100), Duration::from_millis(700))
        } else {
            (super::HEARTBEAT_INTERVAL, super::HEARTBEAT_TIMEOUT)
        }
    }
    pub fn endpoints(&self) -> &[SocketAddrV4] {
        match self {
            Self::Default => &[],
            Self::Single { endpoint } => std::slice::from_ref(endpoint),
            Self::Failover { endpoints, .. } => endpoints,
        }
    }
    pub fn relay(&self) -> Option<DeviceId> {
        match self {
            Self::Failover { relay, .. } => *relay,
            _ => None,
        }
    }
    pub(super) fn accepts_relay(&self, via: DeviceId) -> bool {
        matches!(self, Self::Default) || self.relay() == Some(via)
    }
    pub(super) fn accepts(&self, remote: SocketAddr) -> bool {
        matches!(self, Self::Default) || matches!(remote,SocketAddr::V4(v) if self.endpoints().contains(&v))
    }
    pub fn validate(&self, local: DeviceId, peer: DeviceId) -> anyhow::Result<()> {
        ensure!(peer != local, "cannot set a link policy for the local device");
        if let Self::Failover {
            endpoints,
            probe_seconds,
            failback_seconds,
            relay,
            ..
        } = self
        {
            ensure!(
                (1..=MAX_LINES).contains(&endpoints.len()) && (endpoints.len() >= 2 || relay.is_some()),
                "failover needs at least two paths and at most {MAX_LINES} direct endpoints"
            );
            ensure!(
                (1..=300).contains(probe_seconds),
                "probe interval must be 1–300 seconds"
            );
            ensure!(
                failback_seconds.is_none_or(|n| n <= 3600),
                "failback delay must be 0–3600 seconds"
            );
            ensure!(
                relay.is_none_or(|r| r != peer && r != local),
                "relay must be a third device"
            );
        }
        for (i, endpoint) in self.endpoints().iter().enumerate() {
            let ip = endpoint.ip();
            ensure!(
                endpoint.port() != 0 && !ip.is_unspecified() && !ip.is_multicast() && !ip.is_broadcast(),
                "invalid endpoint {endpoint}"
            );
            ensure!(
                !self.endpoints()[..i].contains(endpoint),
                "duplicate endpoint {endpoint}"
            );
        }
        Ok(())
    }
}

impl LinkPolicies {
    pub fn load(data_dir: &Path, local: DeviceId) -> anyhow::Result<Self> {
        let path = data_dir.join(FILE);
        let contents = match std::fs::read(&path) {
            Ok(contents) => contents,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Self::default()),
            Err(error) => return Err(error).with_context(|| format!("read {}", path.display())),
        };
        Self::parse(&contents, local).with_context(|| format!("validate {}", path.display()))
    }
    fn parse(contents: &[u8], local: DeviceId) -> anyhow::Result<Self> {
        let mut policies = BTreeMap::new();
        for Entry { peer, policy } in serde_json::from_slice::<Vec<Entry>>(contents)? {
            let id = device(&peer)?;
            ensure!(policy != LinkPolicy::Default, "omit default policies from the file");
            policy.validate(local, id)?;
            ensure!(policies.insert(id, policy).is_none(), "duplicate policy for {id}");
        }
        Ok(Self(policies))
    }
    pub fn get(&self, peer: DeviceId) -> &LinkPolicy {
        self.0.get(&peer).unwrap_or(&LinkPolicy::Default)
    }
    pub fn updated(&self, local: DeviceId, peer: DeviceId, policy: LinkPolicy) -> anyhow::Result<Self> {
        policy.validate(local, peer)?;
        let mut next = self.clone();
        if policy == LinkPolicy::Default {
            next.0.remove(&peer);
        } else {
            next.0.insert(peer, policy);
        }
        Ok(next)
    }
    pub fn save(&self, data_dir: &Path) -> anyhow::Result<()> {
        let entries = self
            .0
            .iter()
            .map(|(peer, policy)| Entry {
                peer: peer.to_hex(),
                policy: policy.clone(),
            })
            .collect::<Vec<_>>();
        storage::atomic_write(&data_dir.join(FILE), &serde_json::to_vec_pretty(&entries)?)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn failover() -> LinkPolicy {
        LinkPolicy::Failover {
            endpoints: vec!["10.0.0.1:1".parse().unwrap(), "10.0.0.2:2".parse().unwrap()],
            hot_standby: true,
            probe_seconds: 5,
            failback_seconds: None,
            relay: Some(DeviceId([3; 32])),
        }
    }
    #[test]
    fn policies_roundtrip_preserves_priority_and_legacy_single() {
        let local = DeviceId([0; 32]);
        let peer = DeviceId([1; 32]);
        let other = DeviceId([2; 32]);
        let dir = tempfile::tempdir().unwrap();
        let policies = LinkPolicies::default()
            .updated(local, peer, failover())
            .unwrap()
            .updated(
                local,
                other,
                LinkPolicy::Single {
                    endpoint: "127.0.0.1:5".parse().unwrap(),
                },
            )
            .unwrap();
        policies.save(dir.path()).unwrap();
        assert_eq!(policies, LinkPolicies::load(dir.path(), local).unwrap());
        let next = policies.updated(local, peer, LinkPolicy::Default).unwrap();
        next.save(dir.path()).unwrap();
        assert_eq!(
            LinkPolicies::load(dir.path(), local).unwrap().get(peer),
            &LinkPolicy::Default
        );
        assert_eq!(policies.get(other), next.get(other));
    }
    #[test]
    fn rejects_ambiguous_or_invalid_rules() {
        let local = DeviceId([0; 32]);
        let peer = DeviceId([1; 32]);
        let mut valid = serde_json::to_value(failover()).unwrap();
        valid["peer"] = peer.to_hex().into();
        let parse = |v| LinkPolicies::parse(&serde_json::to_vec(&v).unwrap(), local);
        assert!(parse(vec![valid.clone(), valid.clone()]).is_err());
        for (key, bad) in [
            ("peer", local.to_hex().into()),
            ("relay", peer.to_hex().into()),
            ("relay", local.to_hex().into()),
            ("probe_seconds", 0.into()),
            ("probe_seconds", 301.into()),
            ("failback_seconds", 3601.into()),
            ("unknown", 0.into()),
            ("endpoints", serde_json::json!([])),
            ("endpoints", serde_json::json!(["0.0.0.0:2"])),
            ("endpoints", serde_json::json!(["1.1.1.1:0"])),
            ("endpoints", serde_json::json!(["1.1.1.1:1", "1.1.1.1:1"])),
        ] {
            let mut rule = valid.clone();
            rule[key] = bad;
            assert!(parse(vec![rule]).is_err(), "{key}");
        }
    }
}
