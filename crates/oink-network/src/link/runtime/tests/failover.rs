use super::*;
use crate::test_route::Route;
fn v4(a: SocketAddr) -> std::net::SocketAddrV4 {
    let SocketAddr::V4(v) = a else { panic!() };
    v
}
fn policy(first: SocketAddr, second: SocketAddr, hot: bool, delay: Option<u16>) -> LinkPolicy {
    LinkPolicy::Failover {
        endpoints: vec![v4(first), v4(second)],
        hot_standby: hot,
        probe_seconds: 1,
        failback_seconds: delay,
        relay: None,
    }
}
async fn next_path(config: &mut ConfigPort) -> Box<LinkConnected> {
    timeout(Duration::from_secs(5), async {
        loop {
            match config.next().await.unwrap() {
                ConfigEvent::Connected(c) => return c,
                ConfigEvent::DialFailed { reason, .. } => panic!("dial failed: {reason:?}"),
                _ => (),
            }
        }
    })
    .await
    .expect("new path")
}
async fn lost(config: &mut ConfigPort, old: LinkId) {
    timeout(Duration::from_secs(5), async {
        loop {
            if matches!(config.next().await,Some(ConfigEvent::Lost{link,..}) if link==old) {
                return;
            }
        }
    })
    .await
    .expect("lost previous path");
}
async fn wait_line(layer: &LinkLayer, peer: DeviceId, address: SocketAddr, state: LineState) {
    timeout(Duration::from_secs(5), async {
        while layer.line_states().get(&(peer, address)) != Some(&state) {
            sleep(Duration::from_millis(20)).await
        }
    })
    .await
    .unwrap_or_else(|_| panic!("expected {state:?}, got {:?}", layer.line_states()));
}
async fn dial_path(
    a: &LinkLayer,
    b: &LinkLayer,
    ac: &mut ConfigPort,
    bc: &mut ConfigPort,
    expected: SocketAddr,
) -> LinkId {
    a.dial(b.id(), vec![b.local_addr()], DialMode::All, DialOrigin::Initial)
        .unwrap();
    let (left, right) = tokio::join!(next_path(ac), next_path(bc));
    assert_eq!(left.remote_address, Some(expected));
    a.set_ready(left.link);
    b.set_ready(right.link);
    assert_eq!(a.links().links.len(), 1);
    assert_eq!(b.links().links.len(), 1);
    left.link
}

#[tokio::test]
async fn hot_standby_survives_blackhole_and_returns_only_after_stable_probes() {
    let (a, mut ac, _) = node().await;
    let (b, mut bc, _) = node().await;
    let primary = Route::to(b.local_addr()).await;
    let backup = Route::to(b.local_addr()).await;
    a.apply_policy(b.id(), policy(primary.address, backup.address, true, Some(1)))
        .unwrap();
    let old = dial_path(&a, &b, &mut ac, &mut bc, primary.address).await;
    wait_line(&a, b.id(), backup.address, LineState::Standby).await;
    assert_eq!(connection_counts(&a).await.0, 1, "only one Oink connection admitted");
    assert_eq!(
        connection_counts(&b).await.0,
        2,
        "backup TLS handshake already completed"
    );
    assert!(
        !a.switch_line(b.id(), backup.address).unwrap(),
        "only a recovered higher priority line may be selected"
    );
    primary.up(false);
    lost(&mut ac, old).await;
    let second = dial_path(&a, &b, &mut ac, &mut bc, backup.address).await;
    wait_line(&a, b.id(), primary.address, LineState::Unreachable).await;
    primary.up(true);
    wait_line(&a, b.id(), primary.address, LineState::Recovered).await;
    assert_eq!(a.links().by_peer(b.id()).unwrap().link, second);
    lost(&mut ac, second).await;
    dial_path(&a, &b, &mut ac, &mut bc, primary.address).await;
    drop((primary, backup));
    tokio::join!(a.stop(), b.stop());
}

#[tokio::test]
async fn warm_third_line_takes_over_without_retrying_an_unreachable_primary() {
    let (a, mut ac, _) = node().await;
    let (b, mut bc, _) = node().await;
    let primary = Route::to(b.local_addr()).await;
    let second = Route::to(b.local_addr()).await;
    let third = Route::to(b.local_addr()).await;
    primary.up(false);
    a.apply_policy(
        b.id(),
        LinkPolicy::Failover {
            endpoints: vec![v4(primary.address), v4(second.address), v4(third.address)],
            hot_standby: true,
            probe_seconds: 30,
            failback_seconds: Some(1),
            relay: None,
        },
    )
    .unwrap();
    let old = dial_path(&a, &b, &mut ac, &mut bc, second.address).await;
    wait_line(&a, b.id(), primary.address, LineState::Unreachable).await;
    wait_line(&a, b.id(), third.address, LineState::Standby).await;
    second.up(false);
    lost(&mut ac, old).await;

    let before = primary.packets();
    a.dial(b.id(), vec![], DialMode::All, DialOrigin::BackgroundRetry)
        .unwrap();
    let (left, right) = tokio::join!(next_path(&mut ac), next_path(&mut bc));
    assert_eq!(left.remote_address, Some(third.address));
    // Once ready, recovery checks on higher-priority addresses should resume.
    assert_eq!(primary.packets(), before, "retried dead primary before warm spare");
    a.set_ready(left.link);
    b.set_ready(right.link);
    wait_line(&a, b.id(), primary.address, LineState::Unreachable).await;
    assert!(primary.packets() > before);
    drop((primary, second, third));
    tokio::join!(a.stop(), b.stop());
}

#[tokio::test]
async fn cold_backup_obeys_order_manual_return_and_live_single_line_edit() {
    let (a, mut ac, _) = node().await;
    let (b, mut bc, _) = node().await;
    let primary = Route::to(b.local_addr()).await;
    let backup = Route::to(b.local_addr()).await;
    primary.up(false);
    a.apply_policy(b.id(), policy(primary.address, backup.address, false, None))
        .unwrap();
    a.dial(b.id(), vec![], DialMode::All, DialOrigin::Initial).unwrap();
    timeout(Duration::from_secs(2), async {
        while primary.packets() == 0 {
            sleep(Duration::from_millis(5)).await
        }
    })
    .await
    .unwrap();
    assert_eq!(backup.packets(), 0);
    let (left, right) = tokio::join!(next_path(&mut ac), next_path(&mut bc));
    assert_eq!(left.remote_address, Some(backup.address));
    a.set_ready(left.link);
    b.set_ready(right.link);
    primary.up(true);
    wait_line(&a, b.id(), primary.address, LineState::Recovered).await;
    sleep(Duration::from_millis(1100)).await;
    assert_eq!(a.links().by_peer(b.id()).unwrap().link, left.link);
    assert!(!a.switch_line(b.id(), b.local_addr()).unwrap());
    // Recovery was observed, but the primary goes down again before the click.
    primary.up(false);
    assert!(a.switch_line(b.id(), primary.address).unwrap());
    wait_line(&a, b.id(), primary.address, LineState::Unreachable).await;
    assert_eq!(a.links().by_peer(b.id()).unwrap().link, left.link);
    assert!(!a.switch_line(b.id(), primary.address).unwrap());
    primary.up(true);
    wait_line(&a, b.id(), primary.address, LineState::Recovered).await;
    assert!(a.switch_line(b.id(), primary.address).unwrap());
    lost(&mut ac, left.link).await;
    let current = dial_path(&a, &b, &mut ac, &mut bc, primary.address).await;
    a.apply_policy(
        b.id(),
        LinkPolicy::Single {
            endpoint: v4(primary.address),
        },
    )
    .unwrap();
    assert_eq!(a.links().by_peer(b.id()).unwrap().link, current);
    assert!(a.line_states().is_empty());
    let unused = Route::to(b.local_addr()).await;
    a.update_addresses(b.id(), vec![unused.address]);
    a.apply_policy(
        b.id(),
        LinkPolicy::Single {
            endpoint: v4(backup.address),
        },
    )
    .unwrap();
    lost(&mut ac, current).await;
    dial_path(&a, &b, &mut ac, &mut bc, backup.address).await;
    assert_eq!(unused.packets(), 0);
    drop((primary, backup));
    tokio::join!(a.stop(), b.stop());
}

#[tokio::test]
async fn simultaneous_reconnects_keep_one_direct_path_with_local_policies() {
    let (a, mut ac, _) = node().await;
    let (b, mut bc, _) = node().await;
    let silent = tokio::net::UdpSocket::bind("127.0.0.1:0").await.unwrap();
    let other = silent.local_addr().unwrap();
    a.apply_policy(b.id(), policy(b.local_addr(), other, false, None))
        .unwrap();
    b.apply_policy(a.id(), policy(a.local_addr(), other, false, None))
        .unwrap();
    for round in 0..3 {
        a.dial(b.id(), vec![], DialMode::All, DialOrigin::Initial).unwrap();
        // The other endpoint may already have installed an inbound link.
        match b.dial(a.id(), vec![], DialMode::All, DialOrigin::Initial) {
            Ok(()) | Err(DialRefused::AlreadyLinked) => (),
            Err(e) => panic!("{e:?}"),
        }
        let (left, right) = tokio::join!(next_path(&mut ac), next_path(&mut bc));
        a.set_ready(left.link);
        b.set_ready(right.link);
        assert_eq!(left.remote_address, Some(b.local_addr()));
        assert_eq!(right.remote_address, Some(a.local_addr()));
        assert_eq!(a.links().links.len(), 1);
        assert_eq!(b.links().links.len(), 1);
        if round != 2 {
            a.disconnect(left.link, Disconnect::Sleeping);
            tokio::join!(lost(&mut ac, left.link), lost(&mut bc, right.link));
        }
    }
    tokio::join!(a.stop(), b.stop());
}

#[tokio::test]
async fn authenticated_but_rejected_primary_proceeds_to_the_next_address() {
    let (a, mut ac, _) = node().await;
    let (b, mut bc, _) = node().await;
    let primary = Route::to(b.local_addr()).await;
    let backup = Route::to(b.local_addr()).await;
    // TLS succeeds on both paths, but B only accepts the second source.
    b.apply_policy(
        a.id(),
        LinkPolicy::Single {
            endpoint: v4(backup.address),
        },
    )
    .unwrap();
    a.apply_policy(b.id(), policy(primary.address, backup.address, true, Some(0)))
        .unwrap();
    let id = dial_path(&a, &b, &mut ac, &mut bc, backup.address).await;
    wait_line(&a, b.id(), primary.address, LineState::Unreachable).await;
    assert_eq!(
        a.links().by_peer(b.id()).unwrap().link,
        id,
        "probe must not tear down the good link"
    );
    drop((primary, backup));
    tokio::join!(a.stop(), b.stop());
}

#[tokio::test]
async fn wrong_device_never_promoted() {
    let (a, mut ac, _) = node().await;
    let (b, mut bc, _) = node().await;
    let (other, _, _) = node().await;
    a.apply_policy(b.id(), policy(other.local_addr(), b.local_addr(), true, Some(0)))
        .unwrap();
    let id = dial_path(&a, &b, &mut ac, &mut bc, b.local_addr()).await;
    wait_line(&a, b.id(), other.local_addr(), LineState::IdentityMismatch).await;
    assert_eq!(a.links().by_peer(b.id()).unwrap().link, id);
    assert!(other.links().links.is_empty());
    tokio::join!(a.stop(), b.stop(), other.stop());
}
