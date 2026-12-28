import type {
  GlossaryCategoryCount,
  GlossaryDomain,
  GlossaryEntry,
  GlossarySummary,
} from '@archa/platform';
import { BookOpen, Check, Database, Palette, Search, Trash2, X } from 'lucide-react';
import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { cn } from '../../controls';
import { getGlossaryEntries, listGlossaryCategories, searchGlossary } from './glossary-api';
import {
  clampFocusIndex,
  computeVirtualWindow,
  formatCategoryLabel,
  type GlossaryExpandMode,
  toggleSelectedId,
} from './glossary-logic';

const CARD_HEIGHT = 68;
const SEARCH_DEBOUNCE_MS = 180;

export interface GlossaryModalProps {
  open: boolean;
  onClose: () => void;
  onInsert: (entries: GlossaryEntry[], expandMode: GlossaryExpandMode) => void;
  initialDomain?: GlossaryDomain;
}

export function GlossaryModal({
  open,
  onClose,
  onInsert,
  initialDomain = 'design',
}: GlossaryModalProps) {
  const [domain, setDomain] = useState<GlossaryDomain>(initialDomain);
  const [category, setCategory] = useState<string | undefined>(undefined);
  const [queryInput, setQueryInput] = useState('');
  const [debouncedQuery, setDebouncedQuery] = useState('');
  const [expandMode, setExpandMode] = useState<GlossaryExpandMode>('compact');

  const [categories, setCategories] = useState<GlossaryCategoryCount[]>([]);
  const [domainTotal, setDomainTotal] = useState(0);
  const [items, setItems] = useState<GlossarySummary[]>([]);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const [selectedIds, setSelectedIds] = useState<string[]>([]);
  const [selectedMeta, setSelectedMeta] = useState<Record<string, GlossarySummary>>({});
  const [focusIndex, setFocusIndex] = useState(0);
  const [hoveredId, setHoveredId] = useState<string | null>(null);
  const [detailCache, setDetailCache] = useState<Record<string, GlossaryEntry>>({});
  const [submitting, setSubmitting] = useState(false);

  const [scrollTop, setScrollTop] = useState(0);
  const [viewportHeight, setViewportHeight] = useState(380);
  const listRef = useRef<HTMLDivElement | null>(null);
  const searchInputRef = useRef<HTMLInputElement | null>(null);

  useEffect(() => {
    if (!open) return;
    setScrollTop(0);
    setHoveredId(null);
    setError(null);
    const timer = window.setTimeout(() => searchInputRef.current?.focus(), 0);
    return () => window.clearTimeout(timer);
  }, [open]);

  useEffect(() => {
    const timer = window.setTimeout(() => {
      setDebouncedQuery(queryInput);
    }, SEARCH_DEBOUNCE_MS);
    return () => window.clearTimeout(timer);
  }, [queryInput]);

  useEffect(() => {
    if (!open) return;
    let cancelled = false;
    listGlossaryCategories(domain)
      .then((res) => {
        if (cancelled) return;
        setCategories(res.categories);
        setDomainTotal(res.total);
      })
      .catch((err) => {
        if (cancelled) return;
        setError(err instanceof Error ? err.message : 'Gagal memuat kategori kamus.');
      });
    return () => {
      cancelled = true;
    };
  }, [open, domain]);

  useEffect(() => {
    if (!open) return;
    let cancelled = false;
    setLoading(true);
    setError(null);
    searchGlossary(debouncedQuery, domain, category, 200)
      .then((res) => {
        if (cancelled) return;
        setItems(res);
        setFocusIndex(res.length > 0 ? 0 : -1);
        setScrollTop(0);
        if (listRef.current) listRef.current.scrollTop = 0;
      })
      .catch((err) => {
        if (cancelled) return;
        setError(err instanceof Error ? err.message : 'Gagal mencari istilah kamus.');
      })
      .finally(() => {
        if (!cancelled) setLoading(false);
      });
    return () => {
      cancelled = true;
    };
  }, [open, domain, category, debouncedQuery]);

  const previewId = useMemo(() => {
    if (hoveredId) return hoveredId;
    if (focusIndex >= 0 && focusIndex < items.length) return items[focusIndex]?.id ?? null;
    return null;
  }, [hoveredId, focusIndex, items]);

  useEffect(() => {
    if (!open || !previewId || detailCache[previewId]) return;
    let cancelled = false;
    getGlossaryEntries([previewId])
      .then((entries) => {
        if (cancelled || entries.length === 0) return;
        const entry = entries[0];
        if (!entry) return;
        setDetailCache((prev) => ({ ...prev, [entry.id]: entry }));
      })
      .catch(() => {
        // Preview failure is non-fatal; card summary stays visible.
      });
    return () => {
      cancelled = true;
    };
  }, [open, previewId, detailCache]);

  useEffect(() => {
    if (!open) return;
    const el = listRef.current;
    if (!el) return;
    const update = () => setViewportHeight(el.clientHeight || 380);
    update();
    const ro = new ResizeObserver(update);
    ro.observe(el);
    return () => ro.disconnect();
  }, [open]);

  const toggleItem = useCallback((item: GlossarySummary) => {
    setSelectedIds((prev) => toggleSelectedId(prev, item.id));
    setSelectedMeta((prev) => (prev[item.id] ? prev : { ...prev, [item.id]: item }));
  }, []);

  const removeSelected = useCallback((id: string) => {
    setSelectedIds((prev) => prev.filter((item) => item !== id));
  }, []);

  const handleDomainChange = (next: GlossaryDomain) => {
    if (next === domain) return;
    setDomain(next);
    setCategory(undefined);
    setHoveredId(null);
  };

  const handleInsert = async () => {
    if (selectedIds.length === 0 || submitting) return;
    setSubmitting(true);
    setError(null);
    try {
      const missing = selectedIds.filter((id) => !detailCache[id]);
      let nextCache = detailCache;
      if (missing.length > 0) {
        const fetched = await getGlossaryEntries(missing);
        nextCache = { ...detailCache };
        for (const entry of fetched) nextCache[entry.id] = entry;
        setDetailCache(nextCache);
      }
      const ordered = selectedIds
        .map((id) => nextCache[id])
        .filter((e): e is GlossaryEntry => e !== undefined);
      if (ordered.length > 0) {
        onInsert(ordered, expandMode);
        setSelectedIds([]);
        onClose();
      }
    } catch (err) {
      setError(err instanceof Error ? err.message : 'Gagal mengambil detail istilah terpilih.');
    } finally {
      setSubmitting(false);
    }
  };

  const scrollIntoViewIfNeeded = useCallback((index: number) => {
    const el = listRef.current;
    if (!el || index < 0) return;
    const top = index * CARD_HEIGHT;
    const bottom = top + CARD_HEIGHT;
    if (top < el.scrollTop) {
      el.scrollTop = top;
    } else if (bottom > el.scrollTop + el.clientHeight) {
      el.scrollTop = bottom - el.clientHeight;
    }
  }, []);

  useEffect(() => {
    if (!open) return;
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === 'Escape') {
        e.preventDefault();
        onClose();
        return;
      }
      const inSearch = document.activeElement === searchInputRef.current;
      if (e.key === 'ArrowDown') {
        e.preventDefault();
        setHoveredId(null);
        setFocusIndex((prev) => {
          const next = clampFocusIndex(prev + 1, items.length);
          scrollIntoViewIfNeeded(next);
          return next;
        });
      } else if (e.key === 'ArrowUp') {
        e.preventDefault();
        setHoveredId(null);
        setFocusIndex((prev) => {
          const next = clampFocusIndex(prev - 1, items.length);
          scrollIntoViewIfNeeded(next);
          return next;
        });
      } else if (
        (e.key === 'Enter' || (e.key === ' ' && !inSearch)) &&
        focusIndex >= 0 &&
        focusIndex < items.length
      ) {
        const target = items[focusIndex];
        if (!target) return;
        e.preventDefault();
        toggleItem(target);
      }
    };
    window.addEventListener('keydown', onKeyDown);
    return () => window.removeEventListener('keydown', onKeyDown);
  }, [open, items, focusIndex, onClose, toggleItem, scrollIntoViewIfNeeded]);

  if (!open) return null;

  const selectedSet = new Set(selectedIds);
  const win = computeVirtualWindow(items.length, scrollTop, viewportHeight, CARD_HEIGHT, 4);
  const visibleItems = items.slice(win.startIndex, win.endIndex);
  const previewEntry = previewId ? (detailCache[previewId] ?? null) : null;

  return (
    <div
      className="fixed inset-0 z-50 flex items-center justify-center bg-black/60 p-4 backdrop-blur-sm"
      role="dialog"
      aria-modal="true"
      aria-label="Kamus Istilah"
      onMouseDown={(e) => {
        if (e.target === e.currentTarget) onClose();
      }}
    >
      <div className="flex h-[min(82vh,720px)] w-[min(96vw,980px)] flex-col overflow-hidden rounded-2xl border border-line bg-panel shadow-2xl shadow-black/50">
        {/* Header */}
        <div className="flex items-center justify-between border-b border-line px-4 py-3">
          <div className="flex items-center gap-2.5">
            <span className="flex h-7 w-7 items-center justify-center rounded-lg bg-accent-soft text-accent-fg">
              <BookOpen size={15} />
            </span>
            <div>
              <h2 className="text-[13px] font-semibold text-fg">Kamus Istilah</h2>
              <p className="text-[11px] text-fg-subtle">
                Klik kartu untuk memilih banyak istilah, lalu sisipkan ke prompt.
              </p>
            </div>
          </div>
          <button
            type="button"
            onClick={onClose}
            aria-label="Tutup kamus"
            className="flex h-7 w-7 items-center justify-center rounded-lg text-fg-muted hover:bg-panel-2 hover:text-fg"
          >
            <X size={15} />
          </button>
        </div>

        {/* Search + Domain Tabs */}
        <div className="flex flex-wrap items-center gap-2 border-b border-line bg-panel-2/40 px-4 py-2.5">
          <div className="relative min-w-[220px] flex-1">
            <Search
              size={14}
              className="pointer-events-none absolute left-2.5 top-1/2 -translate-y-1/2 text-fg-subtle"
            />
            <input
              ref={searchInputRef}
              type="text"
              value={queryInput}
              onChange={(e) => setQueryInput(e.target.value)}
              placeholder="Cari istilah, alias, atau tag..."
              className="h-8 w-full rounded-lg border border-line bg-panel pl-8 pr-8 text-[12px] text-fg placeholder:text-fg-subtle focus:border-accent-fg focus:outline-none"
            />
            {queryInput && (
              <button
                type="button"
                onClick={() => setQueryInput('')}
                aria-label="Hapus pencarian"
                className="absolute right-2 top-1/2 -translate-y-1/2 text-fg-subtle hover:text-fg"
              >
                <X size={12} />
              </button>
            )}
          </div>

          <div className="flex items-center gap-1 rounded-lg border border-line bg-panel p-0.5">
            <button
              type="button"
              onClick={() => handleDomainChange('design')}
              className={cn(
                'flex h-7 items-center gap-1.5 rounded-md px-2.5 text-[11px] font-medium transition-colors',
                domain === 'design'
                  ? 'bg-accent-soft text-accent-fg'
                  : 'text-fg-muted hover:text-fg',
              )}
            >
              <Palette size={12} />
              Desain
            </button>
            <button
              type="button"
              onClick={() => handleDomainChange('database')}
              className={cn(
                'flex h-7 items-center gap-1.5 rounded-md px-2.5 text-[11px] font-medium transition-colors',
                domain === 'database'
                  ? 'bg-accent-soft text-accent-fg'
                  : 'text-fg-muted hover:text-fg',
              )}
            >
              <Database size={12} />
              Database
            </button>
          </div>
        </div>

        {/* Body: Categories | Virtualized List | Detail Preview */}
        <div className="grid min-h-0 flex-1 grid-cols-[180px_minmax(0,1fr)_280px]">
          {/* Categories */}
          <aside className="overflow-y-auto border-r border-line p-2">
            <button
              type="button"
              onClick={() => setCategory(undefined)}
              className={cn(
                'mb-0.5 flex w-full items-center justify-between rounded-lg px-2.5 py-1.5 text-left text-[11px]',
                category === undefined
                  ? 'bg-accent-soft font-medium text-accent-fg'
                  : 'text-fg-muted hover:bg-panel-2 hover:text-fg',
              )}
            >
              <span>Semua</span>
              <span className="tabular-nums text-[10px] opacity-80">{domainTotal}</span>
            </button>
            {categories.map((cat) => {
              const active = category === cat.category;
              return (
                <button
                  key={`${cat.domain}:${cat.category}`}
                  type="button"
                  onClick={() => setCategory(cat.category)}
                  className={cn(
                    'mb-0.5 flex w-full items-center justify-between rounded-lg px-2.5 py-1.5 text-left text-[11px]',
                    active
                      ? 'bg-accent-soft font-medium text-accent-fg'
                      : 'text-fg-muted hover:bg-panel-2 hover:text-fg',
                  )}
                >
                  <span className="truncate pr-1">{formatCategoryLabel(cat.category)}</span>
                  <span className="tabular-nums text-[10px] opacity-80">{cat.count}</span>
                </button>
              );
            })}
          </aside>

          {/* Virtualized term cards */}
          <div
            ref={listRef}
            role="listbox"
            aria-label="Daftar istilah"
            aria-multiselectable="true"
            onScroll={(e) => setScrollTop(e.currentTarget.scrollTop)}
            className="relative overflow-y-auto p-2"
          >
            {error && (
              <div className="m-2 rounded-lg border border-red-500/30 bg-red-500/10 px-3 py-2 text-[11px] text-red-300">
                {error}
              </div>
            )}
            {loading && items.length === 0 ? (
              <div className="flex h-full items-center justify-center text-[12px] text-fg-subtle">
                Memuat istilah...
              </div>
            ) : items.length === 0 ? (
              <div className="flex h-full items-center justify-center text-[12px] text-fg-subtle">
                Tidak ada istilah yang cocok.
              </div>
            ) : (
              <div style={{ height: win.totalHeight, position: 'relative' }}>
                <div
                  style={{
                    position: 'absolute',
                    top: win.offsetTop,
                    left: 0,
                    right: 0,
                  }}
                >
                  {visibleItems.map((item, offset) => {
                    const idx = win.startIndex + offset;
                    const selected = selectedSet.has(item.id);
                    const focused = idx === focusIndex;
                    return (
                      <div key={item.id} style={{ height: CARD_HEIGHT }} className="pb-1.5">
                        <button
                          type="button"
                          role="option"
                          aria-selected={selected}
                          onMouseEnter={() => setHoveredId(item.id)}
                          onFocus={() => setFocusIndex(idx)}
                          onClick={() => {
                            setFocusIndex(idx);
                            toggleItem(item);
                          }}
                          className={cn(
                            'flex h-full w-full items-start gap-2.5 rounded-xl border px-3 py-2 text-left transition-colors',
                            selected
                              ? 'border-accent-fg/60 bg-accent-soft/60'
                              : focused
                                ? 'border-line bg-panel-2'
                                : 'border-transparent bg-panel-2/40 hover:border-line hover:bg-panel-2',
                          )}
                        >
                          <span
                            className={cn(
                              'mt-0.5 flex h-4 w-4 shrink-0 items-center justify-center rounded border',
                              selected
                                ? 'border-accent-fg bg-accent-fg text-white'
                                : 'border-line bg-panel',
                            )}
                          >
                            {selected && <Check size={11} strokeWidth={3} />}
                          </span>
                          <span className="min-w-0 flex-1">
                            <span className="flex items-center justify-between gap-2">
                              <span className="truncate text-[12px] font-medium text-fg">
                                {item.term}
                              </span>
                              <span className="shrink-0 text-[10px] text-fg-subtle">
                                {formatCategoryLabel(item.category)}
                              </span>
                            </span>
                            <span className="mt-0.5 block truncate text-[11px] text-fg-muted">
                              {item.short}
                            </span>
                          </span>
                        </button>
                      </div>
                    );
                  })}
                </div>
              </div>
            )}
          </div>

          {/* Detail Preview */}
          <aside className="overflow-y-auto border-l border-line bg-panel-2/30 p-3.5">
            {previewEntry ? (
              <div className="space-y-3 text-[11px]">
                <div>
                  <div className="text-[10px] font-medium uppercase tracking-wide text-fg-subtle">
                    {formatCategoryLabel(previewEntry.category)} · {previewEntry.subcategory}
                  </div>
                  <h3 className="mt-0.5 text-[13px] font-semibold text-fg">{previewEntry.term}</h3>
                  {previewEntry.aliases.length > 0 && (
                    <p className="mt-0.5 text-[10px] text-fg-subtle">
                      Alias: {previewEntry.aliases.join(', ')}
                    </p>
                  )}
                </div>

                <div>
                  <div className="mb-1 text-[10px] font-semibold uppercase tracking-wide text-fg-subtle">
                    Definisi
                  </div>
                  <p className="leading-relaxed text-fg-muted">{previewEntry.definition}</p>
                </div>

                <div>
                  <div className="mb-1 text-[10px] font-semibold uppercase tracking-wide text-fg-subtle">
                    Cuplikan prompt
                  </div>
                  <div className="rounded-lg border border-line bg-panel p-2 leading-relaxed text-fg">
                    {previewEntry.prompt_snippet}
                  </div>
                </div>

                <div>
                  <div className="mb-1 text-[10px] font-semibold uppercase tracking-wide text-fg-subtle">
                    Hindari
                  </div>
                  <p className="rounded-lg border border-amber-500/20 bg-amber-500/5 p-2 leading-relaxed text-amber-200/90">
                    {previewEntry.avoid}
                  </p>
                </div>
              </div>
            ) : (
              <div className="flex h-full items-center justify-center text-center text-[11px] text-fg-subtle">
                Arahkan kursor atau pilih istilah untuk melihat detail definisi, cuplikan prompt,
                dan hal yang perlu dihindari.
              </div>
            )}
          </aside>
        </div>

        {/* Selected Tray Footer */}
        <footer className="flex flex-col gap-2 border-t border-line bg-panel-2/60 px-4 py-2.5">
          {selectedIds.length > 0 && (
            <div className="flex max-h-16 flex-wrap items-center gap-1.5 overflow-y-auto">
              {selectedIds.map((id) => {
                const label = detailCache[id]?.term ?? selectedMeta[id]?.term ?? id;
                return (
                  <span
                    key={id}
                    className="inline-flex items-center gap-1 rounded-md border border-accent-fg/30 bg-accent-soft px-2 py-0.5 text-[11px] text-accent-fg"
                  >
                    <span className="max-w-[180px] truncate">{label}</span>
                    <button
                      type="button"
                      onClick={() => removeSelected(id)}
                      aria-label={`Hapus ${label}`}
                      className="rounded hover:bg-black/15"
                    >
                      <X size={11} />
                    </button>
                  </span>
                );
              })}
            </div>
          )}

          <div className="flex items-center justify-between gap-3">
            <div className="flex items-center gap-3 text-[11px] text-fg-muted">
              <span className="tabular-nums font-medium">{selectedIds.length} terpilih</span>
              {selectedIds.length > 0 && (
                <button
                  type="button"
                  onClick={() => setSelectedIds([])}
                  className="inline-flex items-center gap-1 text-fg-subtle hover:text-fg"
                >
                  <Trash2 size={11} />
                  Hapus semua
                </button>
              )}
              <span className="hidden text-fg-subtle sm:inline">
                ↑↓ navigasi · Spasi/Enter pilih · Esc tutup
              </span>
            </div>

            <div className="flex items-center gap-2">
              <div
                className="flex items-center rounded-lg border border-line bg-panel p-0.5 text-[10px]"
                title="Mode ekspansi saat pesan dikirim"
              >
                <button
                  type="button"
                  onClick={() => setExpandMode('compact')}
                  className={cn(
                    'rounded px-2 py-0.5 font-medium',
                    expandMode === 'compact' ? 'bg-accent-soft text-accent-fg' : 'text-fg-muted',
                  )}
                >
                  Ringkas
                </button>
                <button
                  type="button"
                  onClick={() => setExpandMode('full')}
                  className={cn(
                    'rounded px-2 py-0.5 font-medium',
                    expandMode === 'full' ? 'bg-accent-soft text-accent-fg' : 'text-fg-muted',
                  )}
                >
                  Lengkap
                </button>
              </div>
              <button
                type="button"
                disabled={selectedIds.length === 0 || submitting}
                onClick={() => void handleInsert()}
                className="h-8 rounded-lg bg-accent-fg px-3.5 text-[12px] font-medium text-white transition-opacity hover:opacity-90 disabled:cursor-not-allowed disabled:opacity-40"
              >
                {submitting ? 'Memuat...' : `Sisipkan ${selectedIds.length} istilah`}
              </button>
            </div>
          </div>
        </footer>
      </div>
    </div>
  );
}
