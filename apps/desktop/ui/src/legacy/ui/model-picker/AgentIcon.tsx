import { cn } from '../controls';
import { BrandMark, type Brand } from '../settings/Logo';

const BRAND: Record<string, Brand> = { claude: 'claude', agy: 'agy', codex: 'codex' };
const DOT: Record<string, string> = { claude: 'bg-claude', agy: 'bg-agy', codex: 'bg-codex' };

/** The agent's logo (a dot for agents without one); dimmed when its CLI is not installed. */
export function AgentIcon({ agent, dim, size = 14 }: { agent: string; dim?: boolean; size?: number }) {
  const brand = BRAND[agent];
  if (brand) return <BrandMark brand={brand} size={size} className={cn(dim && 'opacity-40 grayscale')} />;
  return <span className={cn('h-2 w-2 shrink-0 rounded-full', DOT[agent] ?? 'bg-fg-subtle', dim && 'opacity-40')} />;
}
