// @vitest-environment jsdom
import { useState } from 'react';
import { afterEach, beforeAll, describe, it, expect, vi } from 'vitest';
import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { OinkProvider } from 'oink-ui';
import { api } from '../api/client';
import type { LinkTopology, LinkPolicy } from '../api/links';
import { setLanguage } from '../i18n';
import { NetworkPage, type Computer } from './NetworkPage';
import { buildPolicy, draft } from './PolicyEditor';

const devices: Computer[] = [
  { id: 'a', name: 'A', group: 'self', os: 'win' },
  { id: 'b', name: 'B', group: 'online', os: 'mac' },
  { id: 'c', name: 'C', group: 'online', os: 'mac' },
];
const endpoints = ['10.0.0.1:47470', '10.0.0.2:47470'];
const manual: LinkPolicy = {
  mode: 'failover',
  endpoints,
  hot_standby: true,
  probe_seconds: 3,
  failback_seconds: null,
  relay: 'c',
};
function snapshot(policy: LinkPolicy = manual): LinkTopology {
  return {
    peers: {
      b: { policy, current: endpoints[1], via: null, addresses: endpoints, status: { [endpoints[0]]: 'recovered' } },
      c: { policy: { mode: 'default' }, current: null, via: null, addresses: [], status: {} },
    },
    edges: [
      { from: 'a', to: 'b', directed: true, rtt: 0, path: 'direct', via: null },
      { from: 'c', to: 'a', directed: true, rtt: null, path: 'direct', via: null },
      { from: 'b', to: 'c', directed: false, rtt: 10, path: 'relayed', via: 'a' },
    ],
  };
}
function Page({ roster = devices }: { roster?: Computer[] }) {
  const [dirty, setDirty] = useState(false),
    [busy, setBusy] = useState(false);
  return (
    <OinkProvider>
      <NetworkPage devices={roster} dirty={dirty} setDirty={setDirty} busy={busy} setBusy={setBusy} />
    </OinkProvider>
  );
}
beforeAll(() => {
  setLanguage('zh-Hans');
  vi.stubGlobal(
    'ResizeObserver',
    class {
      observe() {}
      disconnect() {}
    },
  );
  Object.defineProperty(window, 'matchMedia', {
    configurable: true,
    value: () => ({ matches: false, addEventListener() {}, removeEventListener() {} }),
  });
});
afterEach(() => {
  cleanup();
  vi.restoreAllMocks();
});
describe('local link policies', () => {
  it('retains zero RTT, both directions and read-only remote links', async () => {
    vi.spyOn(api, 'linkTopology').mockResolvedValue(snapshot());
    render(<Page />);
    await screen.findByText('发出 · 1');
    screen.getByText('接入 · 1');
    screen.getByRole('button', { name: 'A → B 直连 0 ms' });
    screen.getByRole('button', { name: 'C → A 直连 —' });
    fireEvent.click(screen.getByRole('button', { name: 'B — C 经 A 中继 10 ms' }));
    screen.getByText('方向未知 · 1');
    screen.getByText('请在连接两端的设备上编辑策略');
    expect(screen.queryByRole('button', { name: '应用策略' })).toBeNull();
  });
  it('saves only the selected peer, with ordered endpoints and an explicit failback delay', async () => {
    vi.spyOn(api, 'linkTopology').mockResolvedValue(snapshot());
    const save = vi.spyOn(api, 'setLinkPolicy').mockResolvedValue(null);
    render(<Page />);
    fireEvent.click(await screen.findByRole('button', { name: '上移线路 2' }));
    fireEvent.click(screen.getByRole('switch', { name: '自动回切' }));
    fireEvent.change(screen.getByRole('spinbutton', { name: '稳定等待' }), { target: { value: '0' } });
    fireEvent.click(screen.getByRole('button', { name: '应用策略' }));
    await waitFor(() =>
      expect(save).toHaveBeenCalledWith('b', { ...manual, endpoints: [...endpoints].reverse(), failback_seconds: 0 }),
    );
    await screen.findByText('已应用');
  });
  it('supports one direct path plus a third member and removes stale standby fields in single mode', async () => {
    vi.spyOn(api, 'linkTopology').mockResolvedValue(snapshot());
    const save = vi.spyOn(api, 'setLinkPolicy').mockResolvedValue(null);
    render(<Page />);
    fireEvent.click(await screen.findByRole('button', { name: '删除线路 2' }));
    expect((screen.getByRole('switch', { name: '热备' }) as HTMLInputElement).disabled).toBe(true);
    fireEvent.click(screen.getByRole('radio', { name: '单线' }));
    expect(screen.queryByRole('switch', { name: '自动回切' })).toBeNull();
    fireEvent.click(screen.getByRole('button', { name: '应用策略' }));
    await waitFor(() => expect(save).toHaveBeenCalledWith('b', { mode: 'single', endpoint: endpoints[0] }));
  });
  it('only requests a manual return for a recovered endpoint', async () => {
    vi.spyOn(api, 'linkTopology').mockResolvedValue(snapshot());
    const send = vi.spyOn(api, 'switchLinkLine').mockResolvedValue(null);
    render(<Page />);
    fireEvent.click(await screen.findByRole('button', { name: '切换' }));
    await waitFor(() => expect(send).toHaveBeenCalledWith('b', endpoints[0]));
    await screen.findByText('已请求切换');
  });
  it('keeps a draft on the same endpoint through device reordering and focus reversal', async () => {
    vi.spyOn(api, 'linkTopology').mockResolvedValue(snapshot());
    const save = vi.spyOn(api, 'setLinkPolicy').mockResolvedValue(null);
    const page = render(<Page />);
    fireEvent.change(await screen.findByLabelText('线路 1'), { target: { value: '10.0.0.3:47470' } });
    page.rerender(<Page roster={[devices[0], devices[2], devices[1]]} />);
    fireEvent.click(screen.getByRole('button', { name: /B 在线/ }));
    screen.getByText('方向未知 · 1');
    fireEvent.click(screen.getByRole('button', { name: /A 本机/ }));
    screen.getByText('发出 · 1');
    expect((screen.getByLabelText('线路 1') as HTMLInputElement).value).toBe('10.0.0.3:47470');
    fireEvent.click(screen.getByRole('button', { name: '应用策略' }));
    await waitFor(() =>
      expect(save).toHaveBeenCalledWith('b', { ...manual, endpoints: ['10.0.0.3:47470', endpoints[1]] }),
    );
  });
  it('retains a draft after a failed write and allows retry', async () => {
    vi.spyOn(api, 'linkTopology').mockResolvedValue(snapshot());
    const save = vi.spyOn(api, 'setLinkPolicy').mockRejectedValueOnce(new Error('offline')).mockResolvedValue(null);
    render(<Page />);
    fireEvent.click(await screen.findByRole('button', { name: '上移线路 2' }));
    fireEvent.click(screen.getByRole('button', { name: '应用策略' }));
    await screen.findByRole('alert');
    expect((screen.getByLabelText('线路 1') as HTMLInputElement).value).toBe(endpoints[1]);
    fireEvent.click(screen.getByRole('button', { name: '应用策略' }));
    await screen.findByText('已应用');
    expect(save).toHaveBeenCalledTimes(2);
    expect(save.mock.calls[1]).toEqual(save.mock.calls[0]);
  });
  it('offers retry when the first read fails, then shows real policy data', async () => {
    vi.spyOn(api, 'linkTopology').mockRejectedValueOnce(new Error('offline')).mockResolvedValue(snapshot());
    render(<Page />);
    fireEvent.click(await screen.findByRole('button', { name: '重新读取' }));
    expect(((await screen.findByLabelText('线路 1')) as HTMLInputElement).value).toBe(endpoints[0]);
  });
  it('guards duplicates, malformed endpoints and bounds before persistence', () => {
    const v = draft(snapshot().peers.b);
    expect(buildPolicy(v)).toEqual(manual);
    for (const line of [
      '',
      '10.0.0.1:0',
      '1.2.3.4:65536',
      '01.2.3.4:1',
      '224.0.0.1:1',
      '0.0.0.0:2',
      '10.0.0.1:2:3',
      endpoints[0],
    ])
      expect(typeof buildPolicy({ ...v, lines: [endpoints[0], line] })).toBe('string');
    expect(typeof buildPolicy({ ...v, lines: [endpoints[0]], relay: null })).toBe('string');
    expect(typeof buildPolicy({ ...v, probe: '0' })).toBe('string');
    expect(typeof buildPolicy({ ...v, auto: true, delay: '3601' })).toBe('string');
    expect(buildPolicy({ ...v, mode: 'default' })).toEqual({ mode: 'default' });
  });
  it('keeps an invalid draft on screen and never applies it', async () => {
    vi.spyOn(api, 'linkTopology').mockResolvedValue(snapshot());
    const send = vi.spyOn(api, 'setLinkPolicy').mockResolvedValue(null);
    render(<Page />);
    fireEvent.change(await screen.findByLabelText('线路 2'), { target: { value: endpoints[0] } });
    fireEvent.click(screen.getByRole('button', { name: '应用策略' }));
    expect(screen.getByRole('alert').textContent).toBe('线路地址不能重复');
    expect(send).not.toHaveBeenCalled();
    fireEvent.click(screen.getByRole('button', { name: '撤销' }));
    expect((screen.getByLabelText('线路 2') as HTMLInputElement).value).toBe(endpoints[1]);
  });
});
