import { useEffect, useState } from 'react';
import { formatElapsed } from '@archa/protocol';

/** Live "· 1m 05s" next to a running turn; ticks once a second. */
export function Elapsed({ since }: { since?: number }) {
  const [now, setNow] = useState(() => Date.now());
  useEffect(() => {
    if (!since) return;
    const t = setInterval(() => setNow(Date.now()), 1000);
    return () => clearInterval(t);
  }, [since]);
  if (!since) return null;
  return <span className="tabular-nums text-fg-subtle">· {formatElapsed(now - since)}</span>;
}
