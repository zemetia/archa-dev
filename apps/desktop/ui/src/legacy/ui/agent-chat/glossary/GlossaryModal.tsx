import type {
  GlossaryCategoryCount,
  GlossaryDomain,
  GlossaryEntry,
  GlossarySummary,
} from '@archa/platform';
import { BookOpen, Check, Database, Palette, Search, Trash2, X } from 'lucide-react';
import { useCallback, useEffect, useId, useMemo, useRef, useState } from 'react';
import { cn } from '../../controls';
import { getGlossaryEntries, listGlossaryCategories, searchGlossary } from './glossary-api';
import {
  clampFocusIndex,
  computeVirtualWindow,
  formatCategoryLabel,
  type GlossaryExpandMode,
  glossaryKeyAction,
  toggleSelectedId,
  trapTabIndex,
} from './glossary-logic';

const CARD_HEIGHT = 68;
const SEARCH_DEBOUNCE_MS = 180;
/** Hovering across many cards should not fire one IPC call per card. */
const PREVIEW_DEBOUNCE_MS = 80;
const FOCUSABLE = 'button:not([disabled]), input:not([disabled]), [tabindex]:not([tabindex="-1"])';

const SEGMENT_ACTIVE = 'bg-accent-soft text-accent-fg';
const SEGMENT_IDLE = 'text-fg-muted hover:text-fg';
const SECTION_LABEL = 'mb-1 text-[10px] font-semibold uppercase tracking-wide text-fg-subtle';

export interface GlossaryModalProps {
  open: boolean;
  onClose: () => void;
  onInsert: (entries: GlossaryEntry[], expandMode: GlossaryExpandMode) => void;
  initialDomain?: GlossaryDomain;
}

const errorText = (err: unknown, fallback: string) =>
  err instanceof Error ? err.message : typeof err === 'string' ? err : fallback;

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
  const panelRef = useRef<HTMLDivElement | null>(null);
  const listRef = useRef<HTMLDivElement | null>(null);
  const searchInputRef = useRef<HTMLInputElement | null>(null);
  const uid = useId();
  const titleId = `${uid}-title`;
  const listId = `${uid}-list`;
  const optionId = (index: number) => `${uid}-opt-${index}`;

  // Open: focus the search field. Close: give focus back to whatever had it (the "Kamus"
  // button), unless the insert already moved it to the composer.
  useEffect(() => {
    if (!open) return;
    setScrollTop(0);
    setHoveredId(null);
    setError(null);
    const opener = document.activeElement instanceof HTMLElement ? document.activeElement : null;
    const timer = window.setTimeout(() => searchInputRef.current?.focus(), 0);
    return () => {
      window.clearTimeout(timer);
      const active = document.activeElement;
      const focusLost = !active || active === document.body || !!panelRef.current?.contains(active);
      if (focusLost && opener?.isConnected) opener.focus();
    };
  }, [open]);

  useEffect(() => {
    const timer = window.setTimeout(() => setDebouncedQuery(queryInput), SEARCH_DEBOUNCE_MS);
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
      .catch((err: unknown) => {
        if (!cancelled) setError(errorText(err, 'Gagal memuat kategori kamus.'));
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
    searchGlossary(debouncedQuery, domain, category)
      .then((res) => {
        if (cancelled) return;
        setItems(res);
        setFocusIndex(res.length > 0 ? 0 : -1);
        setScrollTop(0);
        if (listRef.current) listRef.current.scrollTop = 0;
      })
      .catch((err: unknown) => {
        if (!cancelled) setError(errorText(err, 'Gagal mencari istilah kamus.'));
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
    return items[focusIndex]?.id ?? null;
  }, [hoveredId, focusIndex, items]);

  useEffect(() => {
    if (!open || !previewId || detailCache[previewId]) return;
    let cancelled = false;
    const timer = window.setTimeout(() => {
      getGlossaryEntries([previewId])
        .then((entries) => {
          const entry = entries[0];
          if (cancelled || !entry) return;
          setDetailCache((prev) => ({ ...prev, [entry.id]: entry }));
        })
        .catch(() => {
          // Preview failure is non-fatal; the card summary stays visible.
        });
    }, PREVIEW_DEBOUNCE_MS);
    return () => {
      cancelled = true;
      window.clearTimeout(timer);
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

  const removeSelected = (id: string) => {
    setSelectedIds((prev) => prev.filter((item) => item !== id));
  };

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
      if (ordered.length === 0) {
        setError('Detail istilah terpilih tidak ditemukan.');
        return;
      }
      onInsert(ordered, expandMode);
      setSelectedIds([]);
      onClose();
    } catch (err) {
      setError(errorText(err, 'Gagal mengambil detail istilah terpilih.'));
    } finally {
      setSubmitting(false);
    }
  };

  const moveFocus = (next: number) => {
    const index = clampFocusIndex(next, items.length);
    setHoveredId(null);
    setFocusIndex(index);
    const el = listRef.current;
    if (!el || index < 0) return;
    const top = index * CARD_HEIGHT;
    const bottom = top + CARD_HEIGHT;
    if (top < el.scrollTop) el.scrollTop = top;
    else if (bottom > el.scrollTop + el.clientHeight) el.scrollTop = bottom - el.clientHeight;
  };

  const trapTab = (e: React.KeyboardEvent) => {
    const panel = panelRef.current;
    if (!panel) return;
    const focusables = [...panel.querySelectorAll<HTMLElement>(FOCUSABLE)];
    const current = focusables.indexOf(document.activeElement as HTMLElement);
    const target = trapTabIndex(current, focusables.length, e.shiftKey);
    if (target === null) return;
    e.preventDefault();
    focusables[target]?.focus();
  };

  // Every key stops here: the app's global shortcuts (Delete, Ctrl+Z, tool letters, Space to
  // pan) must not reach the canvas while the dialog is open.
  const handleKeyDown = (e: React.KeyboardEvent<HTMLDivElement>) => {
    e.stopPropagation();
    if (e.key === 'Tab') {
      trapTab(e);
      return;
    }
    const target = e.target as Node;
    const action = glossaryKeyAction(e.key, {
      inSearch: target === searchInputRef.current,
      inList: !!listRef.current?.contains(target),
    });
    if (!action) return;
    e.preventDefault();
    if (action === 'close') onClose();
    else if (action === 'next') moveFocus(focusIndex + 1);
    else if (action === 'prev') moveFocus(focusIndex - 1);
    else if (action === 'first') moveFocus(0);
    else if (action === 'last') moveFocus(items.length - 1);
    else {
      const item = items[focusIndex];
      if (item) toggleItem(item);
    }
  };

  if (!open) return null;

  const selectedSet = new Set(selectedIds);
  const win = computeVirtualWindow(items.length, scrollTop, viewportHeight, CARD_HEIGHT, 4);
  const visibleItems = items.slice(win.startIndex, win.endIndex);
  const previewEntry = previewId ? (detailCache[previewId] ?? null) : null;
  const activeOption =
    focusIndex >= win.startIndex && focusIndex < win.endIndex ? optionId(focusIndex) : undefined;

  return (
    <div
      className="fixed inset-0 z-50 flex items-center justify-center bg-app/70 p-4 backdrop-blur-sm"
      onMouseDown={(e) => {
        if (e.target === e.currentTarget) onClose();
      }}
    >
      <div
        ref={panelRef}
        role="dialog"
        aria-modal="true"
        aria-labelledby={titleId}
        tabIndex={-1}
        onKeyDown={handleKeyDown}
        className="flex h-[min(82vh,720px)] w-[min(96vw,980px)] flex-col overflow-hidden rounded-2xl border border-line bg-panel shadow-2xl outline-none"
      >
        <div className="flex items-center justify-between border-b border-line px-4 py-3">
          <div className="flex items-center gap-2.5">
            <span className="flex h-7 w-7 items-center justify-center rounded-lg bg-accent-soft text-accent-fg">
              <BookOpen size={15} aria-hidden />
            </span>
            <div>
              <h2 id={titleId} className="text-[13px] font-semibold text-fg">
                Kamus Istilah
              </h2>
              <p className="text-[11px] text-fg-muted">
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
            <X size={15} aria-hidden />
          </button>
        </div>

        <div className="flex flex-wrap items-center gap-2 border-b border-line bg-panel-2/40 px-4 py-2.5">
          <div className="relative min-w-[220px] flex-1">
            <Search
              size={14}
              aria-hidden
              className="pointer-events-none absolute left-2.5 top-1/2 -translate-y-1/2 text-fg-subtle"
            />
            <input
              ref={searchInputRef}
              type="text"
              role="combobox"
              aria-label="Cari istilah"
              aria-expanded="true"
              aria-controls={listId}
              aria-activedescendant={activeOption}
              aria-autocomplete="list"
              value={queryInput}
              onChange={(e) => setQueryInput(e.target.value)}
              placeholder="Cari istilah, alias, atau tag..."
              className="h-8 w-full rounded-lg border border-line bg-panel pl-8 pr-8 text-[12px] text-fg placeholder:text-fg-subtle focus:border-accent-fg focus:outline-none"
            />
            {queryInput && (
              <button
                type="button"
                onClick={() => {
                  setQueryInput('');
                  searchInputRef.current?.focus();
                }}
                aria-label="Hapus pencarian"
                className="absolute right-2 top-1/2 -translate-y-1/2 text-fg-subtle hover:text-fg"
              >
                <X size={12} aria-hidden />
              </button>
            )}
          </div>

          <fieldset className="flex items-center gap-1 rounded-lg border border-line bg-panel p-0.5">
            <legend className="sr-only">Domain</legend>
            {(
              [
                ['design', 'Desain', Palette],
                ['database', 'Database', Database],
              ] as const
            ).map(([value, label, Icon]) => (
              <button
                key={value}
                type="button"
                aria-pressed={domain === value}
                onClick={() => handleDomainChange(value)}
                className={cn(
                  'flex h-7 items-center gap-1.5 rounded-md px-2.5 text-[11px] font-medium transition-colors',
                  domain === value ? SEGMENT_ACTIVE : SEGMENT_IDLE,
                )}
              >
                <Icon size={12} aria-hidden />
                {label}
              </button>
            ))}
          </fieldset>
        </div>

        {error && (
          <div
            role="alert"
            className="border-b border-danger/30 bg-danger/10 px-4 py-2 text-[11px] text-danger"
          >
            {error}
          </div>
        )}

        <div className="grid min-h-0 flex-1 grid-cols-[180px_minmax(0,1fr)_280px]">
          <nav aria-label="Kategori" className="overflow-y-auto border-r border-line p-2">
            {[
              { key: undefined, label: 'Semua', count: domainTotal },
              ...categories.map((c) => ({
                key: c.category,
                label: formatCategoryLabel(c.category),
                count: c.count,
              })),
            ].map(({ key, label, count }) => {
              const active = category === key;
              return (
                <button
                  key={key ?? '*'}
                  type="button"
                  aria-pressed={active}
                  onClick={() => setCategory(key)}
                  className={cn(
                    'mb-0.5 flex w-full items-center justify-between rounded-lg px-2.5 py-1.5 text-left text-[11px]',
                    active
                      ? 'bg-accent-soft font-medium text-accent-fg'
                      : 'text-fg-muted hover:bg-panel-2 hover:text-fg',
                  )}
                >
                  <span className="truncate pr-1">{label}</span>
                  <span className="tabular-nums text-[10px]">{count}</span>
                </button>
              );
            })}
          </nav>

          <div
            ref={listRef}
            id={listId}
            role="listbox"
            aria-label="Daftar istilah"
            aria-multiselectable="true"
            aria-busy={loading}
            tabIndex={-1}
            onScroll={(e) => setScrollTop(e.currentTarget.scrollTop)}
            className="relative overflow-y-auto p-2 outline-none"
          >
            {loading && items.length === 0 ? (
              <div className="flex h-full items-center justify-center text-[12px] text-fg-muted">
                Memuat istilah...
              </div>
            ) : items.length === 0 ? (
              <div className="flex h-full items-center justify-center text-[12px] text-fg-muted">
                Tidak ada istilah yang cocok.
              </div>
            ) : (
              <div style={{ height: win.totalHeight, position: 'relative' }}>
                <div style={{ position: 'absolute', top: win.offsetTop, left: 0, right: 0 }}>
                  {visibleItems.map((item, offset) => {
                    const idx = win.startIndex + offset;
                    const selected = selectedSet.has(item.id);
                    const focused = idx === focusIndex;
                    return (
                      <div key={item.id} style={{ height: CARD_HEIGHT }} className="pb-1.5">
                        {/* Options stay out of the Tab order; arrows move the active one and
                            mousedown keeps focus in the search field (combobox pattern). */}
                        <div
                          id={optionId(idx)}
                          role="option"
                          aria-selected={selected}
                          aria-setsize={items.length}
                          aria-posinset={idx + 1}
                          tabIndex={-1}
                          onMouseEnter={() => setHoveredId(item.id)}
                          onMouseDown={(e) => e.preventDefault()}
                          onClick={() => {
                            setFocusIndex(idx);
                            toggleItem(item);
                          }}
                          className={cn(
                            'flex h-full w-full cursor-pointer items-start gap-2.5 rounded-xl border px-3 py-2 text-left transition-colors',
                            selected
                              ? 'border-accent-fg/60 bg-accent-soft/60'
                              : 'border-transparent bg-panel-2/40 hover:border-line hover:bg-panel-2',
                            focused && 'ring-1 ring-accent-fg',
                          )}
                        >
                          <span
                            aria-hidden
                            className={cn(
                              'mt-0.5 flex h-4 w-4 shrink-0 items-center justify-center rounded border',
                              selected
                                ? 'border-accent-fg bg-accent-fg text-app'
                                : 'border-fg-subtle bg-panel',
                            )}
                          >
                            {selected && <Check size={11} strokeWidth={3} />}
                          </span>
                          <span className="min-w-0 flex-1">
                            <span className="flex items-center justify-between gap-2">
                              <span className="truncate text-[12px] font-medium text-fg">
                                {item.term}
                              </span>
                              <span className="shrink-0 text-[10px] text-fg-muted">
                                {formatCategoryLabel(item.category)}
                              </span>
                            </span>
                            <span className="mt-0.5 block truncate text-[11px] text-fg-muted">
                              {item.short}
                            </span>
                          </span>
                        </div>
                      </div>
                    );
                  })}
                </div>
              </div>
            )}
          </div>

          <aside
            aria-label="Detail istilah"
            className="overflow-y-auto border-l border-line bg-panel-2/30 p-3.5"
          >
            {previewEntry ? (
              <div className="space-y-3 text-[11px]">
                <div>
                  <div className="text-[10px] font-medium uppercase tracking-wide text-fg-muted">
                    {formatCategoryLabel(previewEntry.category)} · {previewEntry.subcategory}
                  </div>
                  <h3 className="mt-0.5 text-[13px] font-semibold text-fg">{previewEntry.term}</h3>
                  {previewEntry.aliases.length > 0 && (
                    <p className="mt-0.5 text-[10px] text-fg-muted">
                      Alias: {previewEntry.aliases.join(', ')}
                    </p>
                  )}
                </div>
                <div>
                  <div className={SECTION_LABEL}>Definisi</div>
                  <p className="leading-relaxed text-fg-muted">{previewEntry.definition}</p>
                </div>
                <div>
                  <div className={SECTION_LABEL}>Cuplikan prompt</div>
                  <div className="rounded-lg border border-line bg-panel p-2 leading-relaxed text-fg">
                    {previewEntry.prompt_snippet}
                  </div>
                </div>
                <div>
                  <div className={SECTION_LABEL}>Hindari</div>
                  <p className="rounded-lg border border-warn/30 bg-warn/10 p-2 leading-relaxed text-warn">
                    {previewEntry.avoid}
                  </p>
                </div>
              </div>
            ) : (
              <div className="flex h-full items-center justify-center text-center text-[11px] text-fg-muted">
                Arahkan kursor atau pilih istilah untuk melihat detail definisi, cuplikan prompt,
                dan hal yang perlu dihindari.
              </div>
            )}
          </aside>
        </div>

        <footer className="flex flex-col gap-2 border-t border-line bg-panel-2/60 px-4 py-2.5">
          {selectedIds.length > 0 && (
            <ul
              aria-label="Istilah terpilih"
              className="flex max-h-16 flex-wrap items-center gap-1.5 overflow-y-auto"
            >
              {selectedIds.map((id) => {
                const label = detailCache[id]?.term ?? selectedMeta[id]?.term ?? id;
                return (
                  <li
                    key={id}
                    className="inline-flex items-center gap-1 rounded-md border border-accent-fg/30 bg-accent-soft px-2 py-0.5 text-[11px] text-accent-fg"
                  >
                    <span className="max-w-[180px] truncate">{label}</span>
                    <button
                      type="button"
                      onClick={() => removeSelected(id)}
                      aria-label={`Hapus ${label}`}
                      className="rounded hover:bg-panel-3"
                    >
                      <X size={11} aria-hidden />
                    </button>
                  </li>
                );
              })}
            </ul>
          )}

          <div className="flex items-center justify-between gap-3">
            <div className="flex items-center gap-3 text-[11px] text-fg-muted">
              <span role="status" className="tabular-nums font-medium">
                {selectedIds.length} terpilih
              </span>
              {selectedIds.length > 0 && (
                <button
                  type="button"
                  onClick={() => setSelectedIds([])}
                  className="inline-flex items-center gap-1 hover:text-fg"
                >
                  <Trash2 size={11} aria-hidden />
                  Hapus semua
                </button>
              )}
              <span className="hidden sm:inline">↑↓ navigasi · Enter pilih · Esc tutup</span>
            </div>

            <div className="flex items-center gap-2">
              <fieldset
                className="flex items-center rounded-lg border border-line bg-panel p-0.5 text-[10px]"
                title="Mode ekspansi saat pesan dikirim"
              >
                <legend className="sr-only">Mode ekspansi saat pesan dikirim</legend>
                {(
                  [
                    ['compact', 'Ringkas'],
                    ['full', 'Lengkap'],
                  ] as const
                ).map(([value, label]) => (
                  <button
                    key={value}
                    type="button"
                    aria-pressed={expandMode === value}
                    onClick={() => setExpandMode(value)}
                    className={cn(
                      'rounded px-2 py-0.5 font-medium',
                      expandMode === value ? SEGMENT_ACTIVE : SEGMENT_IDLE,
                    )}
                  >
                    {label}
                  </button>
                ))}
              </fieldset>
              <button
                type="button"
                disabled={selectedIds.length === 0 || submitting}
                onClick={() => void handleInsert()}
                className="h-8 rounded-lg bg-accent-fg px-3.5 text-[12px] font-medium text-app transition-opacity hover:opacity-90 disabled:cursor-not-allowed disabled:opacity-40"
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
