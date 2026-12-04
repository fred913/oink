//! Device-local overrides for the connection manager.
use anyhow::{Context, ensure};
use oink_foundation::DeviceId;
use serde::Deserialize;
use std::{collections::HashMap, io, net::SocketAddrV4, path::Path};

/// A configured single line is one exact remote QUIC endpoint for a peer.
/// Unconfigured peers use the normal discovery and relay policy.
#[derive(Debug, Default)]
pub struct LinkPolicies(HashMap<DeviceId, SocketAddrV4>);

#[derive(Deserialize)]
#[serde(tag = "mode", rename_all = "snake_case", deny_unknown_fields)]
enum Entry {
    Single { peer: String, endpoint: SocketAddrV4 },
}

impl LinkPolicies {
    pub fn load(data_dir: &Path, local: DeviceId) -> anyhow::Result<Self> {
        let path = data_dir.join("link-policies.json");
        let contents = match std::fs::read(&path) {
            Ok(contents) => contents,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Self::default()),
            Err(error) => return Err(error).with_context(|| format!("read {}", path.display())),
        };
        Self::parse(&contents, local).with_context(|| format!("validate {}", path.display()))
    }

    fn parse(contents: &[u8], local: DeviceId) -> anyhow::Result<Self> {
        let mut policies = HashMap::new();
        for Entry::Single { peer, endpoint } in serde_json::from_slice::<Vec<Entry>>(contents)? {
            ensure!(
                peer.len() == 64 && peer.bytes().all(|b| b.is_ascii_hexdigit()),
                "peer must be a 64-digit hexadecimal device ID"
            );
            let mut bytes = [0; 32];
            for (i, byte) in bytes.iter_mut().enumerate() {
                *byte = u8::from_str_radix(&peer[2 * i..2 * i + 2], 16)?;
            }
            let id = DeviceId(bytes);
            ensure!(id != local, "cannot set a link policy for the local device");
            let ip = endpoint.ip();
            ensure!(
                endpoint.port() != 0 && !ip.is_unspecified() && !ip.is_multicast() && !ip.is_broadcast(),
                "invalid single-line endpoint {endpoint}"
            );
            ensure!(policies.insert(id, endpoint).is_none(), "duplicate policy for {id}");
        }
        Ok(Self(policies))
    }

    pub(super) fn single_line(&self, peer: DeviceId) -> Option<SocketAddrV4> {
        self.0.get(&peer).copied()
    }
}
