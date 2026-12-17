//! Single-client UDP path for loopback failover fixtures. A disabled path
//! silently drops packets in both directions without rebinding the socket.
use std::{
    net::SocketAddr,
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicUsize, Ordering},
    },
};

#[derive(Debug)]
pub struct Route {
    pub address: SocketAddr,
    online: Arc<AtomicBool>,
    received: Arc<AtomicUsize>,
    task: tokio::task::JoinHandle<()>,
}
impl Drop for Route {
    fn drop(&mut self) {
        self.task.abort();
    }
}
impl Route {
    pub async fn to(target: SocketAddr) -> Self {
        assert!(target.ip().is_loopback());
        let socket = tokio::net::UdpSocket::bind("127.0.0.1:0").await.unwrap();
        let address = socket.local_addr().unwrap();
        let online = Arc::new(AtomicBool::new(true));
        let received = Arc::new(AtomicUsize::new(0));
        let pass = online.clone();
        let count = received.clone();
        let task = tokio::spawn(async move {
            let mut client = None;
            let mut packet = [0; 65536];
            loop {
                let (size, source) = match socket.recv_from(&mut packet).await {
                    // A datagram in flight while a Windows test node rebinds can
                    // report ICMP port unreachable on the next socket read.
                    #[cfg(windows)]
                    Err(e) if e.kind() == std::io::ErrorKind::ConnectionReset => continue,
                    result => result.unwrap(),
                };
                let dest = if source == target {
                    client.unwrap()
                } else {
                    client = Some(source);
                    count.fetch_add(1, Ordering::Relaxed);
                    target
                };
                if pass.load(Ordering::Relaxed) {
                    socket.send_to(&packet[..size], dest).await.unwrap();
                }
            }
        });
        Self {
            address,
            online,
            received,
            task,
        }
    }
    pub fn up(&self, on: bool) {
        self.online.store(on, Ordering::Relaxed)
    }
    pub fn packets(&self) -> usize {
        self.received.load(Ordering::Relaxed)
    }
}
