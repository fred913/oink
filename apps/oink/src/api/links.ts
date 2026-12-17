export type LinkPolicy =
  | { mode: 'default' }
  | { mode: 'single'; endpoint: string }
  | {
      mode: 'failover';
      endpoints: string[];
      hot_standby: boolean;
      probe_seconds: number;
      failback_seconds: number | null;
      relay: string | null;
    };

export type LineState = 'probing' | 'standby' | 'recovered' | 'unreachable' | 'identity_mismatch' | 'switching';

export interface PeerRoutes {
  policy: LinkPolicy;
  addresses: string[];
  current: string | null;
  via: string | null;
  status: Record<string, LineState>;
}

export interface NetworkEdge {
  from: string;
  to: string;
  directed: boolean;
  path: 'direct' | 'relayed';
  via: string | null;
  rtt: number | null;
}

export interface LinkTopology {
  peers: Record<string, PeerRoutes>;
  edges: NetworkEdge[];
}
