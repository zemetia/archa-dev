import type { Capability } from '@archa/protocol';
import { capabilitiesOf, type CapabilityAdapters, type ProviderModule } from './types';

/*
 * One registry per capability (blueprint AI_PROVIDERS/01). `register(module)` files the module's key
 * check under `providers` and each adapter it brings under its capability, so adding an aggregator is
 * one new module file plus one line in ./builtin.ts — nothing else in the app changes.
 */

export class CapabilityRegistry<C extends Capability> {
  private items = new Map<string, CapabilityAdapters[C]>();
  constructor(readonly capability: C) {}
  add(provider: string, adapter: CapabilityAdapters[C]) { this.items.set(provider, adapter); }
  get(provider: string): CapabilityAdapters[C] | undefined { return this.items.get(provider); }
  providers(): string[] { return [...this.items.keys()]; }
}

export class ProviderRegistry {
  private modules = new Map<string, ProviderModule>();
  readonly llm = new CapabilityRegistry('llm');
  readonly image = new CapabilityRegistry('image');
  readonly decision = new CapabilityRegistry('decision');

  constructor(modules: ProviderModule[] = []) {
    for (const m of modules) this.register(m);
  }

  register(m: ProviderModule): this {
    if (this.modules.has(m.id)) throw new Error(`Provider "${m.id}" is registered twice`);
    if (!capabilitiesOf(m).length) throw new Error(`Provider "${m.id}" serves no capability`);
    this.modules.set(m.id, m);
    if (m.llm) this.llm.add(m.id, m.llm);
    if (m.image) this.image.add(m.id, m.image);
    if (m.decision) this.decision.add(m.id, m.decision);
    return this;
  }

  get(id: string): ProviderModule | undefined { return this.modules.get(id); }
  list(): ProviderModule[] { return [...this.modules.values()]; }

  /** The adapter `provider` registered for `capability`, if any. */
  adapter<C extends Capability>(capability: C, provider: string): CapabilityAdapters[C] | undefined {
    return (this[capability] as CapabilityRegistry<C>).get(provider);
  }
}
