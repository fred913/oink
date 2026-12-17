import { useEffect, useState } from 'react';
import { Button, Icon, Segmented, Switch } from 'oink-ui';
import { api } from '../api/client';
import type { LinkPolicy, LineState, PeerRoutes } from '../api/links';
import { toFailure } from '../api/transport';
import { OsLogo } from '../devices/icons';
import { tr, problemText, type MessageKey } from '../i18n';
import { isIPv4 } from '../pairing/data';
import type { Computer, EditState } from './NetworkPage';

const modes = { default: 'links|默认', single: 'links|单线', failover: 'links|自动灾备' } as const;
const status: Record<LineState, MessageKey> = {
  probing: 'links|探测中',
  standby: 'links|热备',
  recovered: 'links|已恢复',
  unreachable: 'links|不可达',
  identity_mismatch: 'links|设备不符',
  switching: 'links|正在切换',
};
export function draft(peer: PeerRoutes) {
  const p = peer.policy;
  const lines =
    p.mode === 'failover'
      ? p.endpoints
      : p.mode === 'single'
        ? [p.endpoint]
        : [...new Set([...(peer.current ? [peer.current] : []), ...peer.addresses])].slice(0, 8);
  return {
    mode: p.mode,
    relay: p.mode === 'failover' ? p.relay : null,
    lines: lines.length ? lines : [''],
    hot: p.mode === 'failover' && p.hot_standby,
    probe: String(p.mode === 'failover' ? p.probe_seconds : 5),
    auto: p.mode !== 'failover' || p.failback_seconds !== null,
    delay: String(p.mode === 'failover' ? (p.failback_seconds ?? 15) : 15),
  };
}

export function buildPolicy(v: ReturnType<typeof draft>): LinkPolicy | string {
  if (v.mode === 'default') return { mode: 'default' };
  const lines = v.mode === 'failover' ? v.lines : v.lines.slice(0, 1);
  for (const line of lines) {
    const [ip, port, ...extra] = line.split(':');
    const first = Number(ip.split('.')[0]);
    if (
      extra.length ||
      !isIPv4(ip) ||
      ip.split('.').some((n) => String(+n) !== n) ||
      ip === '0.0.0.0' ||
      ip === '255.255.255.255' ||
      (first >= 224 && first <= 239) ||
      !/^[1-9]\d{0,4}$/.test(port) ||
      +port > 65535
    )
      return tr('links|请输入有效的 IPv4 地址和端口，如 192.168.1.20:47470');
  }
  if (v.mode === 'single') return { mode: 'single', endpoint: lines[0] };
  if (lines.length < 2 && !v.relay) return tr('links|请添加备用地址或选择中继设备');
  if (new Set(lines).size !== lines.length) return tr('links|线路地址不能重复');
  if (!/^\d+$/.test(v.probe) || +v.probe < 1 || +v.probe > 300) return tr('links|探测间隔应为 1–300 秒');
  if (v.auto && (!/^\d+$/.test(v.delay) || +v.delay > 3600)) return tr('links|回切等待应为 0–3600 秒');
  return {
    mode: 'failover',
    relay: v.relay,
    endpoints: lines,
    hot_standby: v.hot && lines.length > 1,
    probe_seconds: +v.probe,
    failback_seconds: v.auto ? +v.delay : null,
  };
}

export function PolicyEditor({
  peer,
  device,
  busy,
  setBusy,
  dirty,
  setDirty,
  relays,
  refresh,
  stale,
}: EditState & {
  peer: PeerRoutes;
  device: Computer;
  relays: Computer[];
  refresh: (policy?: LinkPolicy) => void;
  stale: boolean;
}) {
  const [pending, set] = useState<ReturnType<typeof draft> | null>(null);
  const v = pending ?? draft(peer);
  const [error, fail] = useState('');
  const [saved, say] = useState('');
  useEffect(() => {
    if (!saved) return;
    const timer = window.setTimeout(() => say(''), 3000);
    return () => window.clearTimeout(timer);
  }, [saved]);
  const relayName = relays.find((d) => d.id === peer.via)?.name;
  const via = peer.via ? tr('links|经 {0} 中继', relayName ?? '—') : null;
  const missing = v.relay && !relays.some((d) => d.id === v.relay);
  function update(p: Partial<typeof v>) {
    set({ ...v, ...p });
    setDirty(true);
    fail('');
    say('');
  }
  const multi = v.mode === 'failover';
  const lines = multi ? v.lines : v.lines.slice(0, 1);
  const replace = (i: number, line: string) => update({ lines: v.lines.map((l, j) => (j === i ? line : l)) });
  const move = (i: number, j: number) => {
    const lines = [...v.lines];
    lines.splice(j, 0, ...lines.splice(i, 1));
    update({ lines });
  };
  async function run(action: () => Promise<unknown>, message: string, policy?: LinkPolicy) {
    setBusy(true);
    fail('');
    say('');
    try {
      await action();
      say(message);
      if (policy) {
        set(null);
        setDirty(false);
      }
      refresh(policy);
    } catch (e) {
      fail(problemText(toFailure(e).problem.code));
    } finally {
      setBusy(false);
    }
  }
  function submit() {
    if (multi && missing) return fail(tr('links|请重新选择中继设备'));
    const policy = buildPolicy(v);
    if (typeof policy === 'string') return fail(policy);
    void run(() => api.setLinkPolicy(device.id, policy), tr('links|已应用'), policy);
  }
  return (
    <section className="net-edit">
      <header>
        <small>{tr('links|本机连接策略')}</small>
        <h2>
          <OsLogo os={device.os} />
          {device.name}
        </h2>
      </header>
      <fieldset disabled={busy}>
        <Segmented<LinkPolicy['mode']>
          size="sm"
          block
          aria-label={tr('links|连接模式')}
          value={v.mode}
          onChange={(mode) =>
            update({ mode, lines: mode === 'failover' && !v.relay && v.lines.length < 2 ? [...v.lines, ''] : v.lines })
          }
          options={(['default', 'single', 'failover'] as const).map((value) => ({ value, label: tr(modes[value]) }))}
        />
        <p>
          {multi
            ? tr('links|从上到下依次尝试，仅一条线路传输数据。')
            : v.mode === 'single'
              ? tr('links|只使用指定地址。断线后仅重试此线路，不探测其他线路或使用中继。')
              : tr('links|由 Oink 自动发现地址，必要时通过其他设备中继。')}
        </p>
        {v.mode === 'default' ? (
          <div className="net-now">
            {tr('links|当前线路')} <code>{via ?? peer.current ?? '—'}</code>
          </div>
        ) : (
          <>
            <header>
              <strong>{multi ? tr('links|线路优先级') : tr('links|固定线路')}</strong>
              {multi && (
                <Button
                  size="sm"
                  variant="ghost"
                  leading={<Icon name="plus" />}
                  disabled={v.lines.length >= 8}
                  onClick={() => update({ lines: [...v.lines, ''] })}
                >
                  {tr('links|添加线路')}
                </Button>
              )}
            </header>
            <div className="net-lines">
              {lines.map((line, i) => {
                const active = line !== '' && line === peer.current;
                const state = Object.hasOwn(peer.status, line) ? peer.status[line] : null;
                return (
                  <div key={i} className="net-line">
                    {multi && <b>{i + 1}</b>}
                    <input
                      type="text"
                      list={'addr-' + device.id}
                      aria-label={tr('links|线路 {0}', i + 1)}
                      placeholder={tr('links|IPv4:端口')}
                      autoComplete="off"
                      spellCheck={false}
                      value={line}
                      onChange={(e) => replace(i, e.target.value.trim())}
                    />
                    <small data-on={active}>{active ? tr('links|使用中') : state ? tr(status[state]) : ''}</small>
                    {multi && (
                      <>
                        {!dirty && !active && state === 'recovered' && (
                          <button
                            type="button"
                            disabled={stale}
                            onClick={() => void run(() => api.switchLinkLine(device.id, line), tr('links|已请求切换'))}
                          >
                            {tr('links|切换')}
                          </button>
                        )}
                        <span className="net-actions">
                          {([-1, 1, 0] as const).map((delta) => (
                            <button
                              type="button"
                              key={delta}
                              className="net-icon"
                              aria-label={tr(
                                delta < 0
                                  ? 'links|上移线路 {0}'
                                  : delta > 0
                                    ? 'links|下移线路 {0}'
                                    : 'links|删除线路 {0}',
                                i + 1,
                              )}
                              disabled={
                                delta ? i + delta < 0 || i + delta >= lines.length : lines.length <= (v.relay ? 1 : 2)
                              }
                              onClick={() =>
                                delta ? move(i, i + delta) : update({ lines: lines.filter((_, j) => j !== i) })
                              }
                            >
                              <Icon name={delta < 0 ? 'chevron-up' : delta > 0 ? 'chevron-down' : 'trash'} />
                            </button>
                          ))}
                        </span>
                      </>
                    )}
                  </div>
                );
              })}
              <datalist id={'addr-' + device.id}>
                {peer.addresses.map((a) => (
                  <option key={a} value={a} />
                ))}
              </datalist>
            </div>
            {multi && (relays.length > 0 || v.relay) && (
              <label className="net-relay">
                <span>
                  {tr('links|直连全部失败后')}
                  <small>{via ?? tr('links|中继设备需与两端分别直连。')}</small>
                </span>
                <select
                  aria-label={tr('links|备用中继')}
                  title={relays.find((d) => d.id === v.relay)?.name}
                  value={v.relay ?? ''}
                  onChange={(e) =>
                    update({
                      relay: e.target.value || null,
                      lines: e.target.value && v.lines.length === 2 && !v.lines[1] ? [v.lines[0]] : v.lines,
                    })
                  }
                >
                  <option value="">{tr('links|不使用中继')}</option>
                  {missing && (
                    <option disabled value={v.relay!}>
                      {tr('links|中继已移除')}
                    </option>
                  )}
                  {relays.map((d) => (
                    <option key={d.id} value={d.id}>
                      {d.group === 'offline' ? tr('links|{0}（离线）', d.name) : d.name}
                    </option>
                  ))}
                </select>
              </label>
            )}
            {multi && (
              <div className="net-options">
                <label>
                  <span>
                    {tr('links|热备')}
                    <small>
                      {lines.length > 1
                        ? tr('links|预先建立备用直连，不复制业务流量。')
                        : tr('links|添加第二个直连地址后可启用热备。')}
                    </small>
                  </span>
                  <Switch
                    size="sm"
                    aria-label={tr('links|热备')}
                    disabled={lines.length < 2}
                    checked={v.hot && lines.length > 1}
                    onChange={(hot) => update({ hot })}
                  />
                </label>
                <label>
                  <span>
                    {tr('links|探测高优先级线路')}
                    <small>{tr('links|使用备用线路时检查优先线路是否恢复。')}</small>
                  </span>
                  <span className="net-time">
                    {tr('links|每')}
                    <input
                      type="number"
                      aria-label={tr('links|探测间隔')}
                      min="1"
                      max="300"
                      value={v.probe}
                      onChange={(e) => update({ probe: e.target.value })}
                    />
                    {tr('links|秒')}
                  </span>
                </label>
                <label>
                  <span>
                    {tr('links|自动回切')}
                    <small>
                      {v.auto
                        ? tr('links|恢复后等待一段时间，避免频繁切换。')
                        : tr('links|恢复后保持当前线路，可手动切换。')}
                    </small>
                  </span>
                  <Switch
                    size="sm"
                    aria-label={tr('links|自动回切')}
                    checked={v.auto}
                    onChange={(auto) => update({ auto })}
                  />
                </label>
                {v.auto && (
                  <label>
                    {tr('links|稳定等待')}
                    <span className="net-time">
                      <input
                        type="number"
                        aria-label={tr('links|稳定等待')}
                        min="0"
                        max="3600"
                        value={v.delay}
                        onChange={(e) => update({ delay: e.target.value })}
                      />
                      {tr('links|秒')}
                    </span>
                  </label>
                )}
              </div>
            )}
          </>
        )}
      </fieldset>
      <footer>
        {error ? (
          <small role="alert">{error}</small>
        ) : (
          <small role="status">{dirty ? tr('links|有未应用的更改') : saved}</small>
        )}
        <Button
          size="sm"
          disabled={busy || !dirty}
          onClick={() => {
            set(null);
            setDirty(false);
            fail('');
            say('');
          }}
        >
          {tr('撤销')}
        </Button>
        <Button size="sm" disabled={!dirty || busy || stale} loading={busy} variant="accent" onClick={submit}>
          {tr('links|应用策略')}
        </Button>
      </footer>
    </section>
  );
}
