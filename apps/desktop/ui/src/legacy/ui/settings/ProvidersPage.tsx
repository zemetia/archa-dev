import { useState } from 'react';
import {
  Check, Loader2, Lock, LogIn, Monitor, MonitorCheck, Plus, RefreshCw, Save, Star, Trash2,
} from 'lucide-react';
import type { AccountAgent, AgentAccount, AgentCli } from '@archa/protocol';
import { loadAccounts, toast, useStore } from '../../lib/store';
import { Button, cn, Switch } from '../controls';
import { AccountLoginModal } from './AccountLoginModal';
import { BrandTile, type Brand } from './Logo';
import { call, Chip, Empty, IconAction, Notice, openFolder, PageHeader, SectionTitle, SoonChip } from './kit';

/*
 * Settings → AI providers: every agent CLI's login profiles on one page (blueprint AGENT_BRIDGE/02).
 * The core host owns the profiles; this view only calls `accounts.*` and re-reads on `accounts.changed`.
 */

const AGENT_COPY: Record<AccountAgent, { blurb: string; tone: string; brand: Brand; vendor: string }> = {
  claude: {
    blurb: 'Each account gets its own config folder (CLAUDE_CONFIG_DIR). Sign in once and ArchaDev runs Claude Code as the account you pick.',
    tone: 'bg-claude/15 text-claude', brand: 'claude', vendor: 'Anthropic',
  },
  agy: {
    blurb: 'Tambahkan akun Google langsung di aplikasi tanpa menimpa login komputer Anda. Pilih dan ganti akun tersimpan dengan satu klik.',
    tone: 'bg-agy/15 text-agy', brand: 'agy', vendor: 'Google',
  },
  codex: {
    blurb: 'Each account gets its own CODEX_HOME. Sign in with ChatGPT, or save an OpenAI API key.',
    tone: 'bg-codex/15 text-codex', brand: 'codex', vendor: 'OpenAI',
  },
};

/** Providers that are planned but not wired to a runner yet. */
const UPCOMING: Array<{ brand: Brand; label: string; blurb: string }> = [
  { brand: 'gemini', label: 'Gemini CLI', blurb: 'Google\'s open-source agent CLI, with a Gemini API key or a Google login.' },
  { brand: 'ollama', label: 'Ollama', blurb: 'Local models on this computer — no account, nothing leaves the machine.' },
];

export function ProvidersPage() {
  const data = useStore((s) => s.accounts);
  const [refreshing, setRefreshing] = useState(false);
  const refresh = async () => {
    setRefreshing(true);
    await loadAccounts();
    setRefreshing(false);
  };

  return (
    <>
      <PageHeader title="AI providers"
        description="Sign in to the coding agents ArchaDev can drive. Runs use this computer's own login unless you add accounts — add more to keep work and personal apart, or to switch when one hits its usage limit."
        actions={<Button variant="ghost" onClick={() => void refresh()} title="Re-check logins"><RefreshCw size={13} className={cn(refreshing && 'animate-spin')} />Re-check</Button>} />
      {!data ? (
        <div className="flex items-center gap-2 text-[12px] text-fg-muted"><Loader2 size={14} className="animate-spin" />Checking installed agents…</div>
      ) : (
        <div className="space-y-4">
          <div className="flex flex-wrap gap-1.5">
            {data.clis.map((c) => {
              const ready = c.host.signedIn || data.accounts.some((a) => a.agent === c.id && a.signedIn && a.enabled);
              return (
                <button key={c.id} onClick={() => document.getElementById(`provider-${c.id}`)?.scrollIntoView({ behavior: 'smooth', block: 'start' })}
                  title={!c.bin ? 'CLI not installed' : ready ? 'Ready' : 'No signed-in account'}
                  className="flex h-8 items-center gap-2 rounded-full border border-line bg-panel-2/60 pl-1 pr-3 text-[12px] text-fg-muted hover:bg-panel-3 hover:text-fg">
                  <BrandTile brand={AGENT_COPY[c.id].brand} size="sm" />{c.label}
                  <span className={cn('h-1.5 w-1.5 rounded-full', !c.bin ? 'bg-fg-subtle/50' : ready ? 'bg-ok' : 'bg-warn')} />
                </button>
              );
            })}
          </div>
          {data.clis.map((c) => (
            <ProviderSection key={c.id} cli={c} accounts={data.accounts.filter((a) => a.agent === c.id)} />
          ))}
          <div className="pt-2">
            <SectionTitle>More providers <SoonChip /></SectionTitle>
            <div className="grid grid-cols-2 gap-2">
              {UPCOMING.map((u) => (
                <div key={u.label} className="rounded-xl border border-line bg-panel-2/40 p-3.5">
                  <div className="flex items-center gap-2.5"><BrandTile brand={u.brand} size="sm" muted /><span className="text-[12.5px] font-medium">{u.label}</span></div>
                  <p className="mt-2 text-[11.5px] leading-relaxed text-fg-subtle">{u.blurb}</p>
                </div>
              ))}
            </div>
          </div>
          <p className="flex items-center gap-1.5 text-[11px] text-fg-subtle">
            <Lock size={11} className="shrink-0" />Logins stay on this computer. Profiles folder:
            <button onClick={() => void openFolder(data.profilesDir)} className="truncate font-mono hover:text-fg-muted hover:underline">{data.profilesDir}</button>
          </p>
        </div>
      )}
    </>
  );
}

function ProviderSection({ cli, accounts }: { cli: AgentCli; accounts: AgentAccount[] }) {
  const copy = AGENT_COPY[cli.id];
  return (
    <section id={`provider-${cli.id}`} className="scroll-mt-4 rounded-2xl border border-line bg-panel-2/30 p-5">
      <div className="mb-4 flex items-start gap-3">
        <BrandTile brand={copy.brand} size="lg" />
        <div className="min-w-0 flex-1">
          <div className="flex flex-wrap items-center gap-2">
            <h3 className="text-[15px] font-semibold tracking-tight">{cli.label}</h3>
            <span className="text-[11px] text-fg-subtle">{copy.vendor}</span>
            <CliPill cli={cli} />
          </div>
          <p className="mt-1 max-w-[560px] text-[11.5px] leading-relaxed text-fg-muted">{copy.blurb}</p>
        </div>
      </div>
      <div className="space-y-5">
        <AgentPage agent={cli.id} cli={cli} accounts={accounts} />
      </div>
    </section>
  );
}

function AgentPage({ agent, cli, accounts }: { agent: AccountAgent; cli: AgentCli; accounts: AgentAccount[] }) {
  const [loginModal, setLoginModal] = useState<{ open: boolean; account?: AgentAccount }>({ open: false });
  const defaultAccount = accounts.find((a) => a.isDefault);
  const startAdd = () => setLoginModal({ open: true });
  const addButton = (variant: 'primary' | 'secondary') => (
    <Button variant={variant} onClick={startAdd}><Plus size={13} />Tambah akun</Button>
  );

  return (
    <>
      {!cli.bin && (
        <Notice tone="warn">
          {cli.label} CLI was not found on PATH. You can still add accounts; install the CLI to sign in and run it.
        </Notice>
      )}

      <div>
        <SectionTitle>This computer</SectionTitle>
        <HostCard agent={agent} cli={cli} usedForRuns={!defaultAccount} />
      </div>

      <div>
        <SectionTitle action={addButton('secondary')}>
          Accounts {accounts.length > 0 && <span className="ml-1 font-normal text-fg-subtle">{accounts.length}</span>}
        </SectionTitle>
        <div className="space-y-2">
          {accounts.map((a) => (
            <AccountRow
              key={a.id}
              account={a}
              onRelogin={() => setLoginModal({ open: true, account: a })}
            />
          ))}
          {accounts.length === 0 && (
            <Empty icon={<BrandTile brand={AGENT_COPY[agent].brand} size="md" muted />} title={`No saved ${cli.label} accounts`}
              action={addButton('primary')}>
              Runs use this computer's own login.
            </Empty>
          )}
        </div>
      </div>

      {loginModal.open && (
        <AccountLoginModal
          agent={agent}
          cli={cli}
          existingAccount={loginModal.account}
          onClose={() => setLoginModal({ open: false })}
        />
      )}
    </>
  );
}

/* --------------------------------- host ---------------------------------- */

function HostCard({ agent, cli, usedForRuns }: { agent: AccountAgent; cli: AgentCli; usedForRuns: boolean }) {
  const [busy, setBusy] = useState(false);
  const h = cli.host;
  const saved = !!h.savedAccountId;

  const capture = () => call(setBusy, async (c) => {
    const a = await c.call('accounts.captureHost', { agent: 'agy' });
    toast(`Saved agy login ${a.email || a.name}`);
  });

  return (
    <div className="flex items-center gap-3 rounded-xl bg-panel-2 px-4 py-3">
      <div className="flex h-9 w-9 shrink-0 items-center justify-center rounded-full bg-panel-3 text-fg-muted"><Monitor size={16} /></div>
      <div className="min-w-0 flex-1">
        <div className="flex flex-wrap items-center gap-2 text-[12.5px]">
          {h.signedIn ? (
            <>
              <span className="truncate font-medium">{h.email || 'Signed in'}</span>
              {h.plan && <Chip>{h.plan}</Chip>}
            </>
          ) : h.expired ? (
            <Chip tone="warn">Login kedaluwarsa</Chip>
          ) : <span className="text-fg-muted">Not signed in</span>}
          {saved && <Chip tone="ok"><Check size={10} />Saved</Chip>}
        </div>
        <div className="mt-0.5 text-[11.5px] text-fg-subtle">
          {h.error ? <span className="text-danger">{h.error}</span>
            : h.expired ? 'Sesi login di komputer ini sudah kedaluwarsa. Klik "Tambah akun" untuk login ulang di dalam aplikasi.'
            : agent === 'agy' ? (h.signedIn ? 'Login agy aktif di keyring sistem komputer ini.' : 'Belum ada login agy terdeteksi. Klik "Tambah akun" di bawah untuk login langsung di aplikasi.')
            : usedForRuns ? 'Used for runs — no default account is set.' : 'Not used for runs — a default account is set below.'}
        </div>
      </div>
      {agent === 'agy' && h.signedIn && (
        <Button variant={saved ? 'ghost' : 'primary'} disabled={busy} onClick={capture} title={saved ? 'Save the latest token of this login again' : undefined}>
          {busy ? <Loader2 size={13} className="animate-spin" /> : <Save size={13} />}{saved ? 'Update saved copy' : 'Save as account'}
        </Button>
      )}
    </div>
  );
}

/* ------------------------------- accounts -------------------------------- */

function AccountRow({ account: a, onRelogin }: { account: AgentAccount; onRelogin: () => void }) {
  const [busy, setBusy] = useState<string | null>(null);
  const [confirmDelete, setConfirmDelete] = useState(false);
  const title = a.name;
  const subtitle = a.email && a.email.toLowerCase() !== a.name.toLowerCase() ? a.email : '';

  const update = (patch: { enabled?: boolean; isDefault?: boolean; name?: string }, ok?: string) =>
    call((v) => setBusy(v ? 'update' : null), async (c) => { await c.call('accounts.update', { id: a.id, ...patch }); if (ok) toast(ok); });

  const setOnHost = () => call((v) => setBusy(v ? 'host' : null), async (c) => {
    await c.call('accounts.useOnHost', { id: a.id });
    toast(`agy di komputer ini sekarang memakai ${a.email || a.name}`);
  });

  const remove = () => call((v) => setBusy(v ? 'delete' : null), async (c) => {
    await c.call('accounts.delete', { id: a.id });
    toast(`Akun ${a.name} dihapus`);
  });

  return (
    <div className={cn('rounded-xl border bg-panel-2/40 transition-colors', a.isDefault ? 'border-accent/50' : 'border-line', !a.enabled && 'opacity-60')}>
      <div className="flex items-center gap-3 px-4 py-3">
        <Avatar text={a.email || a.name} agent={a.agent} />
        <div className="min-w-0 flex-1">
          <div className="flex flex-wrap items-center gap-1.5">
            <span className="truncate text-[12.5px] font-medium">{title}</span>
            {a.isDefault && <Chip tone="accent"><Star size={9} fill="currentColor" />Default</Chip>}
            {a.login?.active ? <Chip tone="accent"><Loader2 size={10} className="animate-spin" />Sedang login</Chip>
              : a.signedIn ? <Chip tone="ok">Aktif{a.plan ? ` · ${a.plan}` : ''}</Chip>
              : a.expired ? <Chip tone="warn">Login kedaluwarsa</Chip>
              : <Chip tone="warn">Belum login</Chip>}
            {!a.enabled && <Chip>Nonaktif</Chip>}
          </div>
          <div className="mt-0.5 flex min-w-0 items-center gap-1.5 text-[11px] text-fg-subtle">
            {subtitle && <><span className="truncate">{subtitle}</span><span>·</span></>}
            <button onClick={() => void openFolder(a.dir)} title="Buka folder profil" className="truncate font-mono hover:text-fg-muted hover:underline">{a.dir}</button>
            {!a.managed && <span className="shrink-0">(linked)</span>}
          </div>
        </div>

        {confirmDelete ? (
          <div className="flex items-center gap-1.5">
            <span className="text-[11.5px] text-fg-muted">{a.managed ? 'Hapus akun dan login tersimpan?' : 'Hapus dari daftar? Folder tetap ada.'}</span>
            <Button variant="danger" disabled={busy === 'delete'} onClick={remove}>{busy === 'delete' ? <Loader2 size={13} className="animate-spin" /> : 'Hapus'}</Button>
            <Button variant="ghost" onClick={() => setConfirmDelete(false)}>Batal</Button>
          </div>
        ) : (
          <div className="flex shrink-0 items-center gap-1">
            <Button variant={a.signedIn ? 'ghost' : 'primary'} onClick={onRelogin}>
              <LogIn size={13} />{a.signedIn ? 'Login ulang' : a.expired ? 'Login ulang' : 'Login'}
            </Button>
            {a.agent === 'agy' && a.signedIn && (
              <Button variant="ghost" disabled={busy === 'host'} onClick={setOnHost} title="Gunakan akun ini sebagai login agy aktif di komputer">
                {busy === 'host' ? <Loader2 size={13} className="animate-spin" /> : <MonitorCheck size={13} />}Gunakan akun ini
              </Button>
            )}
            {a.agent !== 'agy' && (
              <IconAction title={a.isDefault ? 'Default untuk chat — klik untuk memakai login komputer ini' : 'Jadikan akun default'} active={a.isDefault}
                onClick={() => update({ isDefault: !a.isDefault }, a.isDefault ? 'Runs use this computer\'s login' : `Runs now use ${a.name}`)}>
                <Star size={14} fill={a.isDefault ? 'currentColor' : 'none'} />
              </IconAction>
            )}
            <div className="px-1.5"><Switch checked={a.enabled} label={a.enabled ? `Disable ${a.name}` : `Enable ${a.name}`} onChange={(v) => update({ enabled: v })} /></div>
            <IconAction title="Hapus akun" onClick={() => setConfirmDelete(true)}><Trash2 size={14} /></IconAction>
          </div>
        )}
      </div>
    </div>
  );
}

/* -------------------------------- helpers -------------------------------- */

function Avatar({ text, agent }: { text: string; agent: AccountAgent }) {
  return (
    <span className={cn('flex h-9 w-9 shrink-0 items-center justify-center rounded-full text-[13px] font-semibold uppercase', AGENT_COPY[agent].tone)}>
      {text.trim().charAt(0) || '?'}
    </span>
  );
}

function CliPill({ cli }: { cli: AgentCli | undefined }) {
  if (!cli) return null;
  if (!cli.bin) return <Chip tone="warn">Not installed</Chip>;
  if (cli.error) return <span title={`${cli.bin}
${cli.error}`}><Chip tone="warn">Found, failed to run</Chip></span>;
  return <span title={cli.bin}><Chip tone="ok">Installed{cli.version ? ` · ${cli.version.replace(/^[^\d]*/, '').split(' ')[0]}` : ''}</Chip></span>;
}

