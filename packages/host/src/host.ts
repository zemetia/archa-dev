import { z } from 'zod';
import { newId, type Author } from '@archa/schema';
import type { Channel, ClientInfo, CoreMethods, Message, MethodName } from '@archa/protocol';
import { sweepShots } from '@archa/protocol/node';
import { AccountManager, ChatRunner, McpServerManager, MemoryStore, ProviderStore, randomPersona, SkillManager, type McpCommand, type ProviderStoreOptions } from '@archa/agents';
import { AgentExecutor } from '@archa/mcp';
import { HostContext, type Connection } from './context';
import { createRouter, type Router } from './router';
import { DocumentFiles } from './files';
import { documentRoutes } from './domains/documents';
import { exportRoutes } from './domains/export';
import { agentToolRoutes } from './domains/agent-tools';
import { browserRoutes, type BrowserBridge } from './domains/browser';
import { captureRoutes, type CaptureBridge } from './domains/capture';
import { chatRoutes } from './domains/chat';
import { libraryRoutes } from './domains/library';
import { accountRoutes, mcpServerRoutes, memoryRoutes, skillRoutes } from './domains/settings';
import { appRoutes } from './domains/app';
import { providerRoutes } from './domains/providers';

export type HostOptions = {
  /** The app's main-process browser; omitted when headless (browser tools then report that they need the app). */
  browser?: BrowserBridge;
  /** The app's page capture (hidden Chromium windows); omitted when headless. */
  capture?: CaptureBridge;
  /** How a launched agent starts `archa mcp` (the CLI bundle, run by node or by Electron as node). */
  mcpCommand: () => McpCommand;
  /** The `archa` CLI bundle, for Settings → Connect. */
  cliPath: string;
  version?: string;
  /**
   * The host serves app windows: each window restores its own files (workspace.restore), so it starts with no
   * document; open-file lists, backups of unsaved work and timed auto-save run. Off for headless and tests.
   */
  windows?: boolean;
  /** Model API layer overrides (tests: a MemoryVault, a mocked fetch, a temp providers.json). */
  providers?: Omit<ProviderStoreOptions, 'changed'>;
};

const clientInfoSchema = z.object({
  kind: z.enum(['renderer', 'cli', 'mcp']), name: z.string().min(1).max(200), agentId: z.string().max(200).optional(),
  runId: z.string().regex(/^[A-Za-z0-9_-]{1,64}$/).optional(),
});

type Invoke = { [M in MethodName]: (params: CoreMethods[M]['params'], conn: Connection) => CoreMethods[M]['result'] | Promise<CoreMethods[M]['result']> };

/**
 * The core host (blueprint ARCHITECTURE/01): every open document and every connected client. The
 * composition root that wires the domain modules to the shared HostContext and the agent stores.
 * Runs in the app's utility process or in-process in the CLI (headless); no Electron.
 */
export class Host {
  readonly ctx = new HostContext();
  readonly accounts = new AccountManager((accountId) => this.ctx.broadcast('accounts.changed', accountId ? { accountId } : {}));
  readonly skills = new SkillManager(() => this.ctx.broadcast('skills.changed', {}));
  /** Agent memory: global plus the document's own (blueprint AGENT_BRIDGE/07). */
  readonly memory = new MemoryStore((docId) => this.ctx.activeDataDir(docId), () => this.ctx.broadcast('memory.changed', {}));
  readonly mcpServers = new McpServerManager(() => this.ctx.broadcast('mcp.changed', {}));
  /** Model APIs: LLM, Image generator and Decision AI providers (blueprint AI_PROVIDERS). */
  readonly providers: ProviderStore;
  readonly chat: ChatRunner;
  readonly files: DocumentFiles;
  readonly router: Router;
  /** Every RPC method, callable directly (tests, in-process callers); requests from clients take the same path. */
  readonly handlers: Invoke;
  private executors = new Map<string, AgentExecutor>();

  constructor(opts: HostOptions) {
    const { ctx } = this;
    this.providers = new ProviderStore({ ...opts.providers, changed: () => ctx.broadcast('providers.changed', {}) });
    this.chat = new ChatRunner(ctx, { accounts: this.accounts, skills: this.skills, memory: this.memory, mcpServers: this.mcpServers }, opts.mcpCommand);
    this.files = new DocumentFiles(ctx, opts.windows ?? false);
    const executor = (conn: Connection) => this.executor(conn);
    this.router = createRouter([
      ['documents', documentRoutes(ctx, this.files, this.chat)],
      ['export', exportRoutes(ctx)],
      ['agent-tools', agentToolRoutes(ctx, this.skills, executor, (runId, tool, phase) => this.chat.revision(runId, tool, phase))],
      ['browser', browserRoutes(ctx, executor, opts.browser, (runId) => this.chat.browserAllowed(runId))],
      ['capture', captureRoutes(ctx, executor, opts.capture)],
      ['chat', chatRoutes(ctx, this.chat)],
      ['library', libraryRoutes(ctx)],
      ['accounts', accountRoutes(this.accounts)],
      ['skills', skillRoutes(ctx, this.skills)],
      ['memory', memoryRoutes(this.memory)],
      ['mcp-servers', mcpServerRoutes(this.mcpServers)],
      ['providers', providerRoutes(ctx, this.providers, executor)],
      ['app', appRoutes(ctx, { version: opts.version ?? '1.20.0', cliPath: opts.cliPath, mcpCommand: opts.mcpCommand })],
    ]);
    this.handlers = Object.fromEntries(Object.keys(this.router.routes).map((m) => [m, (p: unknown, c: Connection) => this.router.call(m, p, c)])) as Invoke;
    if (!opts.windows) ctx.newDoc('Untitled');
    sweepShots();
  }

  attach(channel: Channel, raw: ClientInfo): Connection {
    const { ctx } = this;
    const id = newId();
    const client = clientInfoSchema.parse(raw);
    // Agents work under a session name, never the CLI id: a launched run takes its thread's name,
    // a terminal (listen-mode) agent gets one per connection (blueprint AGENT_BRIDGE/03 → Sessions).
    const run = client.runId ? this.chat.identity(client.runId) : null;
    const taken = [...ctx.connections.values()].map((c) => c.author.name ?? '');
    const author: Author = client.kind === 'renderer'
      ? { kind: 'user', id: `window-${id}`, name: 'You' }
      : run
        ? { kind: 'agent', id: `${run.agent}:${run.threadId}`, name: run.persona }
        : { kind: 'agent', id: `${client.agentId ?? client.name}:${id}`, name: randomPersona([], [...taken, ...this.chat.active().map((r) => r.persona)]) };
    const conn: Connection = { id, channel, client, author, connectedAt: Date.now(), ...(run ? { threadId: run.threadId } : {}) };
    ctx.connections.set(id, conn);
    channel.onMessage((msg) => void this.onMessage(conn, msg));
    if (client.kind !== 'renderer') ctx.broadcast('agents.changed', ctx.agents());
    return conn;
  }

  detach(conn: Connection) {
    this.ctx.connections.delete(conn.id);
    this.executors.delete(conn.id);
    if (conn.client.kind !== 'renderer') this.ctx.broadcast('agents.changed', this.ctx.agents());
  }

  /** Stops agent logins and runs; call before the process exits. */
  async shutdown() {
    this.files.dispose();
    this.accounts.shutdown();
    await this.chat.shutdown();
  }

  private async onMessage(conn: Connection, msg: Message) {
    if (msg.t !== 'req') return;
    try {
      const result = await this.router.call(msg.method, msg.params, conn);
      conn.channel.send({ t: 'res', id: msg.id, ok: true, result });
    } catch (e) {
      const err = e as Error & { code?: string };
      conn.channel.send({ t: 'res', id: msg.id, ok: false, error: { code: err.code ?? 'INTERNAL', message: err.message } });
    }
  }

  private executor(conn: Connection) {
    let ex = this.executors.get(conn.id);
    if (!ex) { ex = new AgentExecutor(this.ctx, conn); this.executors.set(conn.id, ex); }
    return ex;
  }
}
