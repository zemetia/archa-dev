import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import {
  ArrowUp,
  BookOpen,
  FileText,
  ImagePlus,
  ListX,
  Loader2,
  Settings,
  Square,
  UserRound,
  Zap,
} from 'lucide-react';
import { GUIDES, threadOf, type ChatMode, type ModelCatalog } from '@archa/protocol';
import { imageFiles } from '../../../lib/chatImages';
import { loadSkills, runOfThread, toast, useStore } from '../../../lib/store';
import { cn } from '../../controls';
import { Dropdown, type DropdownOption } from '../../Dropdown';
import { browserStore, keys, loadPrefs, ModelPicker, savePick, type AgentChoice, type Pick } from '../../model-picker';
import { GlossaryModal } from '../glossary';
import { InlineBadgeEditor, type InlineBadgeEditorHandle } from './InlineBadgeEditor';
import { offersClearQueue, primaryAction } from './composer-action';
import { findSlashQuery } from './inline-editor-logic';
import { ModeDropdown } from './ModeDropdown';
import { QueuedMessages } from './QueuedMessages';
import { SlashMenu, type SlashOption } from './SlashMenu';

function remembered(key: string, fallback: string) {
  try {
    return localStorage.getItem(key) ?? fallback;
  } catch {
    return fallback;
  }
}
function remember(key: string, value: string) {
  try {
    localStorage.setItem(key, value);
  } catch {
    /* storage blocked: choice lasts this session */
  }
}

export function ChatComposer({
  registerFocus,
}: {
  registerFocus?: (fn: (() => void) | null) => void;
}) {
  const info = useStore((s) => s.info);
  const docId = useStore((s) => s.activeDocId);
  const docName = useStore((s) => s.docs.find((d) => d.id === s.activeDocId)?.name);
  const client = useStore((s) => s.client);
  const thread = useStore((s) => s.chatThread);
  const running = useStore((s) => runOfThread(s.runs, s.chatThread));
  const draft = useStore((s) => s.chatDraft);
  const queuedCount = useStore((s) =>
    s.chatThread ? (s.chatQueue[s.chatThread]?.length ?? 0) : 0,
  );

  const chatMode = useStore((s) => s.chatMode);
  const threadRole = useStore((s) => (s.chatThread ? s.chat.find((m) => threadOf(m) === s.chatThread && m.orchestra)?.orchestra : undefined));
  const threadStarted = useStore((s) => !!s.chatThread && s.chat.some((m) => threadOf(m) === s.chatThread));
  const mode: ChatMode = threadStarted ? (threadRole && 'lead' in threadRole ? 'orchestrate' : 'chat') : chatMode;
  const isWorker = !!threadRole && 'parent' in threadRole;
  const setMode = (m: ChatMode) => {
    useStore.setState({ chatMode: m });
    remember('archa.chatMode', m);
  };

  const [pick, setPickState] = useState<Pick>(() => {
    const kv = browserStore();
    const agent = remembered(keys.agent, 'claude');
    const model = remembered(keys.model(agent), '');
    const prefs = loadPrefs(kv, agent, model);
    return { agent, model, effort: prefs.effort ?? '', fast: prefs.fast };
  });
  const { agent, model } = pick;
  const [account, setAccount] = useState('');
  const [sending, setSending] = useState(false);
  const [editorEmpty, setEditorEmpty] = useState(true);
  const [dropping, setDropping] = useState(false);
  const [glossaryOpen, setGlossaryOpen] = useState(false);

  const accounts = useStore((s) => s.accounts?.accounts);
  const clis = useStore((s) => s.accounts?.clis);
  const selection = useStore((s) => s.selection);
  const doc = useStore((s) => s.doc);
  const editorRef = useRef<InlineBadgeEditorHandle>(null);
  const reserved = useRef<string | null>(null);
  const prevSelKey = useRef<string>('');

  const setPick = (next: Pick) => {
    setPickState(next);
    savePick(browserStore(), next);
  };
  const setAgent = (a: string) => {
    const m = remembered(keys.model(a), '');
    const prefs = loadPrefs(browserStore(), a, m);
    setPickState({ agent: a, model: m, effort: prefs.effort ?? '', fast: prefs.fast });
    remember(keys.agent, a);
    setAccount('');
  };
  const choose = (next: Pick) => {
    if (next.agent !== agent) setAccount('');
    setPick(next);
  };

  useEffect(() => {
    registerFocus?.(() => editorRef.current?.focus());
    return () => registerFocus?.(null);
  }, [registerFocus]);

  // Apply empty-state suggestion drafts into the inline editor.
  useEffect(() => {
    if (!draft) return;
    editorRef.current?.setPlainText(draft);
    useStore.setState({ chatDraft: '' });
    editorRef.current?.focus();
  }, [draft]);

  // Push canvas selection changes directly into the inline editor as atomic component badges.
  const selKey = selection.join(',');
  useEffect(() => {
    if (selKey === prevSelKey.current) return;
    prevSelKey.current = selKey;
    if (!selKey || !doc) return;
    const nodes = selection.map((id) => doc.get(id)).filter((n) => !!n);
    if (nodes.length === 0) return;
    editorRef.current?.applyComponentSelection(
      nodes.map((n) => n.id),
      nodes.map((n) => n.name),
    );
  }, [selKey, selection, doc]);

  const available = info?.agents.find((a) => a.id === agent);
  useEffect(() => {
    if (!info || available) return;
    const first = info.agents.find((a) => a.available) ?? info.agents[0];
    if (first) setAgent(first.id);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [info, available]);

  const agentAccounts = (accounts ?? []).filter((a) => a.agent === agent && a.enabled);
  const defaultAccount = agentAccounts.find((a) => a.isDefault);
  useEffect(() => {
    if (account && account !== 'host' && !agentAccounts.some((a) => a.id === account)) setAccount('');
  }, [account, agentAccounts]);

  const agentChoices: AgentChoice[] = (info?.agents ?? []).map((a) => {
    const broken = a.error ?? clis?.find((c) => c.id === a.id)?.error;
    return { id: a.id, label: a.label, available: a.available, ...(broken ? { error: broken } : {}) };
  });
  const loadCatalog = useCallback(
    (id: string, refresh: boolean): Promise<ModelCatalog> => {
      if (!client) return Promise.reject(new Error('Not connected'));
      return client.call('agents.models', { agent: id, refresh });
    },
    [client],
  );

  const accountOptions: Array<DropdownOption<string>> = [
    { value: '', label: `Default · ${defaultAccount ? defaultAccount.email || defaultAccount.name : "this computer's login"}` },
    { value: 'host', label: "This computer's login" },
    ...agentAccounts.map((a) => ({ value: a.id, label: a.email || a.name, note: a.signedIn ? undefined : 'Signed out', description: a.plan || undefined })),
  ];

  const warm = () => {
    if (!client || !docId || !available?.available) return;
    const threadId = thread ?? reserved.current ?? undefined;
    client
      .call('chat.warm', { docId, agent, model: model || undefined, account: account || undefined, threadId })
      .then((r) => {
        if (!thread) reserved.current = r.threadId;
      })
      .catch(() => {
        /* warming is best-effort */
      });
  };
  useEffect(() => {
    reserved.current = null;
  }, [docId, agent, model, account]);

  const onDragOver = (e: React.DragEvent) => {
    if (!e.dataTransfer.types.includes('Files')) return;
    e.preventDefault();
    e.dataTransfer.dropEffect = 'copy';
    setDropping(true);
  };
  const onDrop = (e: React.DragEvent) => {
    if (!e.dataTransfer.types.includes('Files')) return;
    e.preventDefault();
    setDropping(false);
    const files = imageFiles(e.dataTransfer);
    if (files.length) editorRef.current?.addImageFiles(files);
    else toast('Only images can be attached', 'error');
  };

  // `/` skill & guide menu
  const skills = useStore((s) => s.skills);
  const [slash, setSlash] = useState<{ start: number; end: number; query: string } | null>(null);
  const [slashIndex, setSlashIndex] = useState(0);
  const slashOptions: SlashOption[] = useMemo(() => {
    if (!slash) return [];
    const q = slash.query.toLowerCase();
    const seen = new Set<string>();
    const all: SlashOption[] = [];
    for (const s of skills?.skills ?? []) {
      const name = s.name.toLowerCase();
      if (s.error || seen.has(name) || !/^[a-z0-9][a-z0-9-]*$/.test(name)) continue;
      seen.add(name);
      all.push({
        name,
        description: s.description,
        source: s.source === 'archadev' ? 'Skill' : s.source === 'builtin' ? 'Built-in' : `Skill · ${s.source}`,
      });
    }
    for (const [name, g] of Object.entries(GUIDES)) {
      if (!seen.has(name)) all.push({ name, description: `${g.title} — ${g.when}`, source: 'Guide' });
    }
    const rank = (o: SlashOption) =>
      o.name.startsWith(q) ? 0 : o.name.includes(q) ? 1 : o.description.toLowerCase().includes(q) ? 2 : 3;
    return all
      .map((o) => [o, rank(o)] as const)
      .filter(([, r]) => r < 3)
      .sort((a, b) => a[1] - b[1])
      .map(([o]) => o)
      .slice(0, 12);
  }, [slash, skills]);

  const handleSlashText = useCallback(
    (textBeforeCaret: string | null) => {
      if (textBeforeCaret === null) {
        setSlash(null);
        return;
      }
      const found = findSlashQuery(textBeforeCaret);
      if (!found) {
        setSlash(null);
        return;
      }
      if (!skills) void loadSkills();
      setSlash(found);
      setSlashIndex(0);
    },
    [skills],
  );

  const pickSlash = (name: string) => {
    if (!slash) return;
    editorRef.current?.pickSlash(slash.start, slash.end, name);
    setSlash(null);
  };

  const handleEditorKeyDown = (e: React.KeyboardEvent<HTMLDivElement>): boolean => {
    if (slash && slashOptions.length > 0) {
      if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
        e.preventDefault();
        setSlashIndex((i) => (i + (e.key === 'ArrowDown' ? 1 : slashOptions.length - 1)) % slashOptions.length);
        return true;
      }
      if (e.key === 'Enter' || e.key === 'Tab') {
        e.preventDefault();
        pickSlash(slashOptions[slashIndex]!.name);
        return true;
      }
      if (e.key === 'Escape') {
        e.preventDefault();
        setSlash(null);
        return true;
      }
    }
    return false;
  };

  const send = async (now = false) => {
    const serialized = editorRef.current?.serialize();
    if (!client || !docId || !serialized || (!serialized.prompt.trim() && !serialized.images.length && !serialized.focus.length) || sending || !available?.available) {
      return;
    }
    setSending(true);
    try {
      const threadId = thread ?? reserved.current ?? undefined;
      const text =
        serialized.prompt.trim() ||
        (serialized.images.length > 1 ? 'Use the attached images.' : 'Use the attached image.');
      const r = await client.call('chat.send', {
        docId,
        agent,
        model: model || undefined,
        effort: model && pick.effort ? pick.effort : undefined,
        fastMode: model && pick.fast ? true : undefined,
        account: account || undefined,
        prompt: text,
        threadId,
        now: running ? now : undefined,
        mode: threadStarted ? undefined : mode,
        focus: serialized.focus,
        images: serialized.images.length ? serialized.images : undefined,
      });
      reserved.current = null;
      editorRef.current?.clear();
      useStore.setState({ chatDraft: '', chatThread: r.threadId });
    } catch (e) {
      toast((e as Error).message, 'error');
    } finally {
      setSending(false);
    }
  };

  const canSend = !editorEmpty && !!available?.available && !sending;
  const action = primaryAction({
    running: !!running,
    hasContent: !editorEmpty,
    queued: queuedCount,
  });
  const clearQueue = offersClearQueue({
    running: !!running,
    hasContent: !editorEmpty,
    queued: queuedCount,
  });
  const placeholder = running
    ? `${running.persona} is working — Enter queues a follow-up, Ctrl+Enter sends it now`
    : mode === 'orchestrate'
      ? 'Describe the job — the lead splits it across a team…'
      : 'Describe what to design… (/ for skills)';

  return (
    <div
      onDragOver={onDragOver}
      onDragLeave={(e) => {
        if (!e.currentTarget.contains(e.relatedTarget as Element | null)) setDropping(false);
      }}
      onDrop={onDrop}
      className={cn(
        'relative shrink-0 rounded-2xl border border-line bg-panel p-2 transition-colors focus-within:border-accent/60',
        dropping && 'border-accent bg-accent-soft',
      )}
    >
      {dropping && (
        <div className="pointer-events-none absolute inset-0 z-10 flex items-center justify-center gap-2 rounded-2xl text-[12px] font-medium text-accent-fg">
          <ImagePlus size={15} />
          Drop to attach
        </div>
      )}
      {slash && <SlashMenu options={slashOptions} activeIndex={slashIndex} onHover={setSlashIndex} onPick={pickSlash} />}
      {thread && <QueuedMessages threadId={thread} persona={running?.persona ?? 'the agent'} />}
      <div className="flex items-center gap-1.5 px-1 pb-1">
        <span
          title="The agent works on this document"
          className="flex h-6 max-w-[140px] shrink-0 items-center gap-1 rounded-md border border-line px-1.5 text-[11px] text-fg-muted"
        >
          <FileText size={11} className="shrink-0" />
          <span className="truncate">{docName ?? 'Canvas'}</span>
        </span>
        <ModeDropdown mode={mode} locked={threadStarted} worker={isWorker} onChange={setMode} />
        <button
          type="button"
          title="Buka Kamus istilah desain, SVG, dan database"
          onClick={() => setGlossaryOpen(true)}
          className="flex h-6 shrink-0 items-center gap-1 rounded-md border border-line px-1.5 text-[11px] text-fg-muted hover:bg-panel-2 hover:text-fg"
        >
          <BookOpen size={11} className="shrink-0" />
          <span>Kamus</span>
        </button>
      </div>
      <GlossaryModal
        open={glossaryOpen}
        onClose={() => setGlossaryOpen(false)}
        onInsert={(entries, expandMode) =>
          editorRef.current?.insertGlossaryEntries(entries, expandMode)
        }
      />
      <InlineBadgeEditor
        ref={editorRef}
        placeholder={placeholder}
        onFocus={warm}
        onBlur={() => setSlash(null)}
        onEmptyChange={setEditorEmpty}
        onSlashText={handleSlashText}
        onKeyDown={handleEditorKeyDown}
        onSubmit={(now) => void send(now)}
      />
      <div className="flex items-center gap-0.5">
        <ModelPicker className="flex-1" agents={agentChoices} value={pick} onChange={choose} loadCatalog={loadCatalog} />
        {action === 'send-now' && running ? (
          <button
            type="button"
            title={`Send now — stops ${running.persona}'s current turn (Ctrl+Enter). Enter queues instead.`}
            disabled={!canSend}
            onClick={() => void send(true)}
            className="flex h-8 w-8 shrink-0 items-center justify-center rounded-full bg-agent text-fg shadow-lg shadow-agent/30"
          >
            <Zap size={14} />
          </button>
        ) : action === 'stop' && running ? (
          <>
            {clearQueue && thread && (
              <button
                type="button"
                title="Clear the queue (the running turn keeps going)"
                onClick={() => void client?.call('chat.clearQueue', { threadId: thread })}
                className="flex h-8 w-8 shrink-0 items-center justify-center rounded-full text-fg-subtle hover:bg-panel-3 hover:text-fg"
              >
                <ListX size={14} />
              </button>
            )}
            <button
              type="button"
              title={`Stop ${running.persona}${queuedCount ? ' (queued messages pause until you resume them)' : ''}`}
              onClick={() => void client?.call('chat.stop', { runId: running.runId })}
              className="flex h-8 w-8 shrink-0 items-center justify-center rounded-full bg-agent/20 text-agent ring-1 ring-agent/40 hover:bg-agent/30"
            >
              <Square size={11} fill="currentColor" strokeWidth={0} />
            </button>
          </>
        ) : (
          <button
            type="button"
            title="Send (Enter)"
            disabled={!canSend}
            onClick={() => void send()}
            className={cn(
              'flex h-8 w-8 shrink-0 items-center justify-center rounded-full bg-accent text-fg shadow-lg shadow-accent/30 transition-opacity',
              !canSend && 'opacity-30 shadow-none',
            )}
          >
            {sending ? <Loader2 size={14} className="animate-spin" /> : <ArrowUp size={15} strokeWidth={2.5} />}
          </button>
        )}
      </div>
      <div className="mt-1 flex items-center gap-1 border-t border-line px-0.5 pt-1.5 text-[11px] text-fg-subtle">
        <UserRound size={11} className="ml-1 shrink-0" />
        {agentAccounts.length > 0 ? (
          <Dropdown className="flex-1" value={account} options={accountOptions} onChange={setAccount} header="Sign in as" title="Account this run signs in as" menuWidth={260} />
        ) : (
          <span className="min-w-0 flex-1 truncate px-1">This computer&apos;s login</span>
        )}
        <button
          type="button"
          title="Manage agent accounts"
          onClick={() => useStore.setState({ settingsOpen: true })}
          className="flex h-6 shrink-0 items-center gap-1 rounded-md px-1.5 hover:bg-panel-3 hover:text-fg-muted"
        >
          <Settings size={11} />
          Accounts
        </button>
      </div>
      {available && !available.available && (
        <p className="mt-1.5 px-1 text-[11px] text-warn">
          {available.label} CLI not found on PATH, or the archa CLI is not built (pnpm cli).
        </p>
      )}
    </div>
  );
}
