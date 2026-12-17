import { useEffect, useState } from 'react';
import { Button, Icon, confirm } from 'oink-ui';
import { api } from '../api/client';
import { toFailure } from '../api/transport';
import type { LinkPolicy, LinkTopology, NetworkEdge } from '../api/links';
import type { Device } from '../devices/types';
import { OsLogo } from '../devices/icons';
import { tr, problemText } from '../i18n';
import { PolicyEditor } from './PolicyEditor';
import './links.css';

export type Computer = Pick<Device, 'id' | 'group' | 'name' | 'os'>;
export interface EditState {
  dirty: boolean;
  setDirty: (dirty: boolean) => void;
  busy: boolean;
  setBusy: (busy: boolean) => void;
}
export function discardChanges() {
  return confirm({ title: tr('links|放弃未应用的更改？'), confirmText: tr('links|放弃') });
}

export function NetworkPage({ devices, ...edit }: EditState & { devices: Computer[] }) {
  const [data, show] = useState<LinkTopology | null>(null);
  const [error, report] = useState('');
  const [version, refresh] = useState(0);
  useEffect(() => {
    // One outstanding snapshot at a time. Never let an old response replace
    // a saved policy or the next page's data.
    let stopped = false;
    let timer: number;
    let slow: number;
    async function read() {
      slow = window.setTimeout(() => {
        if (!stopped) report(tr('links|读取连接状态超时'));
      }, 4000);
      try {
        const snapshot = await api.linkTopology();
        if (!stopped) {
          show(snapshot);
          report('');
        }
      } catch (e) {
        if (!stopped) report(problemText(toFailure(e).problem.code));
      } finally {
        window.clearTimeout(slow);
        if (!stopped) timer = window.setTimeout(read, 1000);
      }
    }
    void read();
    return () => {
      stopped = true;
      window.clearTimeout(timer);
      window.clearTimeout(slow);
    };
  }, [version]);
  const local = devices.find((d) => d.group === 'self');
  const [focus, setFocus] = useState('');
  const [choice, setChoice] = useState('');
  const members = devices.filter((d) => d === local || data?.peers[d.id]);
  const selected = members.find((d) => d.id === focus) ?? local;
  const others = members.filter((d) => d !== selected);
  const target = others.find((d) => d.id === choice) ?? others.find((d) => d === local) ?? others[0];
  // Device list order can change while the user is editing (e.g. offline).
  useEffect(() => {
    if (target && !choice) setChoice(target.id);
    if ((choice && target?.id !== choice) || (focus && selected?.id !== focus)) {
      edit.setDirty(false);
      setFocus(selected?.id ?? '');
      setChoice(target?.id ?? '');
    }
  }, [selected?.id, target?.id, choice, focus, edit.setDirty]);
  if (!data || !local || !selected)
    return (
      <div className="net-page net-empty" role="status">
        {error || tr('links|正在读取连接状态…')}
        {error && (
          <Button size="sm" onClick={() => refresh((v) => v + 1)}>
            {tr('links|重新读取')}
          </Button>
        )}
      </div>
    );

  const peer = selected === local ? target : target === local ? selected : null;
  const rows = others.map((d) => {
    const edge = data.edges.find(
      (e) => (e.from === selected.id && e.to === d.id) || (e.to === selected.id && e.from === d.id),
    );
    return { d, edge, group: !edge ? 3 : !edge.directed ? 2 : edge.from === selected.id ? 0 : 1 };
  });
  const localId = local.id;
  const selectedId = selected.id;
  async function choose(id: string, other = '') {
    if (edit.busy || (id === selectedId && (!other || other === target?.id))) return;
    const nextChoice = other || (id === localId ? selectedId : localId);
    const nextPeer = id === localId ? nextChoice : nextChoice === localId ? id : null;
    if (edit.dirty && nextPeer !== peer?.id) {
      if (!(await discardChanges())) return;
      edit.setDirty(false);
    }
    setFocus(id);
    setChoice(nextChoice);
  }
  const names = [tr('links|发出'), tr('links|接入'), tr('links|方向未知'), tr('links|未确认连接')];
  return (
    <div className="net-page">
      <section className="net-map">
        <header>
          <strong>{tr('links|设备连接')}</strong>
          <span>{tr('links|{0} 台设备', members.length)}</span>
          {error && (
            <Button variant="outline" size="sm" onClick={() => refresh((v) => v + 1)} leading={<Icon name="refresh" />}>
              {tr('links|重新读取')}
            </Button>
          )}
        </header>
        {error && (
          <small role="alert">
            {error} · {tr('links|显示上次读取的状态')}
          </small>
        )}
        <Graph devices={members} edges={data.edges} selected={selected.id} peer={target?.id} choose={choose} />
        {rows.length > 0 && (
          <div className="net-list">
            <header>
              <strong title={selected.name}>{selected.name}</strong>
              <small>{tr('links|箭头表示连接发起方向')}</small>
            </header>
            <div className="net-groups">
              {names.map((label, index) => {
                const group = rows.filter((row) => row.group === index);
                return (
                  group.length > 0 && (
                    <div key={label}>
                      <small>
                        {label} · {group.length}
                      </small>
                      {group.map(({ d, edge }) => (
                        <button
                          type="button"
                          key={d.id}
                          aria-pressed={d === target}
                          onClick={() => void choose(selected.id, d.id)}
                        >
                          <OsLogo os={d.os} />
                          <b title={d.name}>{d.name}</b>
                          <span>{edge ? latency(edge) : '—'}</span>
                          <Icon name="chevron-right" />
                        </button>
                      ))}
                    </div>
                  )
                );
              })}
            </div>
          </div>
        )}
      </section>
      {peer ? (
        <PolicyEditor
          key={peer.id}
          peer={data.peers[peer.id]}
          device={peer}
          relays={members.filter((d) => d !== local && d !== peer)}
          {...edit}
          refresh={(policy?: LinkPolicy) => {
            if (policy)
              show((prev) =>
                prev && prev.peers[peer.id]
                  ? {
                      ...prev,
                      peers: { ...prev.peers, [peer.id]: { ...prev.peers[peer.id], policy } },
                    }
                  : prev,
              );
            refresh((v) => v + 1);
          }}
          stale={!!error}
        />
      ) : (
        <div className="net-empty">
          <Icon name="link" />
          {!target ? tr('links|添加设备后即可设置连接策略') : tr('links|请在连接两端的设备上编辑策略')}
        </div>
      )}
    </div>
  );
}
function rtt(edge: NetworkEdge) {
  return edge.rtt === null ? '—' : edge.rtt + ' ms';
}
function latency(edge: NetworkEdge) {
  const text = rtt(edge);
  return edge.path === 'relayed' ? tr('links|中继 {0}', text) : text;
}
function locations(count: number, pivot: number) {
  if (count === 1) return [[50, 50]];
  if (count === 2)
    return [
      [22, 50],
      [78, 50],
    ];
  if (count === 3)
    return [
      [50, 17],
      [21, 81],
      [79, 81],
    ];
  if (count === 4)
    return [
      [21, 16],
      [79, 16],
      [79, 84],
      [21, 84],
    ];
  return Array.from({ length: count }, (_, i) => {
    if (i === pivot) return [20, Math.min(50, 175 / (count - 1))];
    const row = i < pivot ? i : i - 1;
    return [80, ((row + 0.5) * 100) / (count - 1)];
  });
}
function Graph({
  devices,
  edges,
  selected,
  peer,
  choose,
}: {
  devices: Computer[];
  edges: NetworkEdge[];
  selected: string;
  peer?: string;
  choose: (id: string, other?: string) => void;
}) {
  const points = locations(
    devices.length,
    devices.findIndex((d) => d.id === selected),
  );
  const at = (id: string) => points[devices.findIndex((d) => d.id === id)];
  const name = (id: string) => devices.find((d) => d.id === id)?.name;
  const large = devices.length > 4;
  return (
    <div className="net-canvas">
      <div className="net-graph" style={large ? { minHeight: (devices.length - 1) * 86 } : undefined}>
        {edges.map((edge) => {
          const a = at(edge.from),
            b = at(edge.to);
          const focused = selected === edge.from || selected === edge.to;
          if (!a || !b || (!focused && devices.length > 3)) return null;
          const other = selected === edge.from ? edge.to : edge.from;
          const angle = `atan2(${b[1] - a[1]}cqh, ${b[0] - a[0]}cqw)`;
          const detail = edge.via ? tr('links|经 {0} 中继', name(edge.via) ?? '—') : tr('links|直连');
          const label = [name(edge.from), edge.directed ? '→' : '—', name(edge.to), detail, rtt(edge)].join(' ');
          return (
            <div
              key={edge.from + edge.to}
              className="net-edge"
              data-active={focused && other === peer}
              data-relay={edge.path === 'relayed'}
            >
              <svg width="100%" height="100%" aria-hidden>
                <line x1={a[0] + '%'} x2={b[0] + '%'} y1={a[1] + '%'} y2={b[1] + '%'} />
              </svg>
              <button
                type="button"
                title={label}
                aria-label={label}
                style={{ left: (a[0] + b[0]) / 2 + '%', top: (a[1] + b[1]) / 2 + '%' }}
                onClick={() => (focused ? choose(selected, other) : choose(edge.from, edge.to))}
              >
                {edge.directed && (
                  <span style={{ transform: `rotate(${angle})` }}>
                    <Icon name="arrow-right" />
                  </span>
                )}
                {latency(edge)}
              </button>
            </div>
          );
        })}
        {devices.map((d, i) => (
          <button
            key={d.id}
            type="button"
            className="net-node"
            aria-pressed={selected === d.id}
            style={{ left: points[i][0] + '%', top: points[i][1] + '%' }}
            onClick={() => choose(d.id)}
          >
            <OsLogo os={d.os} />
            <span>
              <strong title={d.name}>{d.name}</strong>
              <small>
                <i data-offline={d.group === 'offline'} />
                {d.group === 'self' ? tr('本机') : d.group === 'online' ? tr('在线') : tr('离线')}
              </small>
            </span>
          </button>
        ))}
      </div>
    </div>
  );
}
