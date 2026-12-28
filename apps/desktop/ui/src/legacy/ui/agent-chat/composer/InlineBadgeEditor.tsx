import { forwardRef, useCallback, useEffect, useImperativeHandle, useRef, useState } from 'react';
import type { GlossaryEntry } from '@archa/platform';
import type { ChatImage } from '@archa/protocol';
import { formatGlossaryBadgeLabel, type GlossaryExpandMode } from '../glossary';
import { imageFiles, MAX_CHAT_IMAGES, toChatImage } from '../../../lib/chatImages';
import { toast } from '../../../lib/store';
import { cn } from '../../controls';
import { ImagePreviews } from './ImagePreviews';
import {
  formatComponentBadgeLabel,
  formatImageBadgeLabel,
  imagePreviews,
  isTokensEmpty,
  samePreviews,
  serializeComposerTokens,
  shouldReplaceAutoComponentBadge,
  type ComposerToken,
  type ImagePreview,
  type SerializedComposer,
} from './inline-editor-logic';

export interface InlineBadgeEditorHandle {
  focus: () => void;
  clear: () => void;
  setPlainText: (text: string) => void;
  applyComponentSelection: (nodeIds: string[], names: string[]) => void;
  insertGlossaryEntries: (entries: GlossaryEntry[], expandMode: GlossaryExpandMode) => void;
  addImageFiles: (files: File[]) => void;
  pickSlash: (start: number, end: number, name: string) => void;
  serialize: () => SerializedComposer;
  isEmpty: () => boolean;
}

export interface InlineBadgeEditorProps {
  placeholder: string;
  onFocus?: () => void;
  onBlur?: () => void;
  onEmptyChange?: (empty: boolean) => void;
  onSlashText?: (textBeforeCaret: string | null) => void;
  onKeyDown?: (e: React.KeyboardEvent<HTMLDivElement>) => boolean;
  onSubmit?: (now: boolean) => void;
  className?: string;
}

const BADGE_ATTR = 'data-badge-kind';
const BADGE_ID_ATTR = 'data-badge-id';
const BADGE_BASE_CLASS =
  'mx-0.5 inline-flex select-none items-center gap-1 rounded-md border px-1.5 py-px align-baseline text-[11px] font-medium leading-[16px]';
const IMAGE_BADGE_CLASS = `${BADGE_BASE_CLASS} border-line bg-panel-2 font-mono text-fg-muted`;
const COMPONENT_BADGE_CLASS = `${BADGE_BASE_CLASS} border-accent/40 bg-accent-soft text-accent-fg`;
const GLOSSARY_BADGE_CLASS = `${BADGE_BASE_CLASS} border-ok/40 bg-ok/10 text-ok`;

let badgeSeq = 1;
const nextBadgeId = (prefix: string) => `${prefix}-${badgeSeq++}`;

function isBadgeEl(node: Node | null): node is HTMLSpanElement {
  return node instanceof HTMLElement && node.hasAttribute(BADGE_ATTR);
}

/** Finds the atomic badge immediately before the current collapsed caret, if any. */
function badgeBeforeCaret(root: HTMLElement): HTMLSpanElement | null {
  const sel = window.getSelection();
  if (!sel || sel.rangeCount === 0 || !sel.isCollapsed) return null;
  const range = sel.getRangeAt(0);
  if (!root.contains(range.startContainer)) return null;

  const { startContainer, startOffset } = range;
  if (startContainer.nodeType === Node.TEXT_NODE) {
    if (startOffset > 0) return null;
    const prev = startContainer.previousSibling;
    return isBadgeEl(prev) ? prev : null;
  }
  if (startContainer === root && startOffset > 0) {
    const prev = root.childNodes[startOffset - 1] ?? null;
    return isBadgeEl(prev) ? prev : null;
  }
  return null;
}

/** Finds the atomic badge immediately after the current collapsed caret, if any. */
function badgeAfterCaret(root: HTMLElement): HTMLSpanElement | null {
  const sel = window.getSelection();
  if (!sel || sel.rangeCount === 0 || !sel.isCollapsed) return null;
  const range = sel.getRangeAt(0);
  if (!root.contains(range.startContainer)) return null;

  const { startContainer, startOffset } = range;
  if (startContainer.nodeType === Node.TEXT_NODE) {
    if (startOffset < (startContainer.textContent?.length ?? 0)) return null;
    const next = startContainer.nextSibling;
    return isBadgeEl(next) ? next : null;
  }
  if (startContainer === root && startOffset < root.childNodes.length) {
    const next = root.childNodes[startOffset] ?? null;
    return isBadgeEl(next) ? next : null;
  }
  return null;
}

function placeCaretAfter(node: Node) {
  const sel = window.getSelection();
  if (!sel) return;
  const range = document.createRange();
  range.setStartAfter(node);
  range.collapse(true);
  sel.removeAllRanges();
  sel.addRange(range);
}

function placeCaretAtEnd(root: HTMLElement) {
  const sel = window.getSelection();
  if (!sel) return;
  const range = document.createRange();
  range.selectNodeContents(root);
  range.collapse(false);
  sel.removeAllRanges();
  sel.addRange(range);
}

function createBadgeSpan(
  kind: 'image' | 'component' | 'glossary',
  id: string,
  label: string,
  title?: string,
): HTMLSpanElement {
  const span = document.createElement('span');
  span.contentEditable = 'false';
  span.setAttribute(BADGE_ATTR, kind);
  span.setAttribute(BADGE_ID_ATTR, id);
  span.className =
    kind === 'image'
      ? IMAGE_BADGE_CLASS
      : kind === 'component'
        ? COMPONENT_BADGE_CLASS
        : GLOSSARY_BADGE_CLASS;
  if (title) span.title = title;
  span.textContent = label;
  return span;
}

/**
 * Lightweight contentEditable composer with inline atomic badges:
 * - Image paste/drop inserts `[Image #1]`, `[Image #2]`, ... at the caret.
 * - Clicking a component on the canvas inserts a component badge inline (single or `"A +N more"`).
 * - Clicking another component replaces the last auto-inserted badge unless the user typed or clicked
 *   inside the editor after it was inserted.
 * - Pressing Backspace once deletes an adjacent badge completely.
 */
export const InlineBadgeEditor = forwardRef<InlineBadgeEditorHandle, InlineBadgeEditorProps>(
  function InlineBadgeEditor(
    { placeholder, onFocus, onBlur, onEmptyChange, onSlashText, onKeyDown, onSubmit, className },
    ref,
  ) {
    const editorRef = useRef<HTMLDivElement>(null);
    const imagesRef = useRef<Map<string, ChatImage>>(new Map());
    const componentsRef = useRef<Map<string, { nodeIds: string[]; label: string }>>(new Map());
    const glossaryRef = useRef<
      Map<string, { entry: GlossaryEntry; label: string; expandMode: GlossaryExpandMode }>
    >(new Map());
    const lastAutoBadgeIdRef = useRef<string | null>(null);
    const committedByUserRef = useRef(false);
    const [empty, setEmpty] = useState(true);
    const [previews, setPreviews] = useState<ImagePreview[]>([]);

    const readTokens = useCallback((): ComposerToken[] => {
      const root = editorRef.current;
      if (!root) return [];
      const tokens: ComposerToken[] = [];
      const walk = (node: Node) => {
        if (node.nodeType === Node.TEXT_NODE) {
          const text = (node.textContent ?? '').replace(/\u200B/g, '');
          if (text) tokens.push({ kind: 'text', text });
          return;
        }
        if (isBadgeEl(node)) {
          const kind = node.getAttribute(BADGE_ATTR);
          const id = node.getAttribute(BADGE_ID_ATTR) ?? '';
          if (kind === 'image') {
            const img = imagesRef.current.get(id);
            if (img) tokens.push({ kind: 'image', id, image: img });
          } else if (kind === 'component') {
            const comp = componentsRef.current.get(id);
            if (comp) tokens.push({ kind: 'component', id, nodeIds: comp.nodeIds, label: comp.label });
          } else if (kind === 'glossary') {
            const gl = glossaryRef.current.get(id);
            if (gl) {
              tokens.push({
                kind: 'glossary',
                id,
                entry: gl.entry,
                label: gl.label,
                expandMode: gl.expandMode,
              });
            }
          }
          return;
        }
        if (node instanceof HTMLBRElement) {
          tokens.push({ kind: 'text', text: '\n' });
          return;
        }
        if (node instanceof HTMLDivElement && node !== root && tokens.length > 0) {
          tokens.push({ kind: 'text', text: '\n' });
        }
        for (const child of node.childNodes) walk(child);
      };
      walk(root);
      return tokens;
    }, []);

    const syncState = useCallback(() => {
      const root = editorRef.current;
      if (!root) return;
      // Keep image badge numbering sequential in exact document order.
      let imgIdx = 0;
      const aliveImages = new Set<string>();
      const aliveComponents = new Set<string>();
      const aliveGlossary = new Set<string>();
      for (const el of root.querySelectorAll(`[${BADGE_ATTR}]`)) {
        const kind = el.getAttribute(BADGE_ATTR);
        const id = el.getAttribute(BADGE_ID_ATTR) ?? '';
        if (kind === 'image') {
          imgIdx += 1;
          aliveImages.add(id);
          const want = formatImageBadgeLabel(imgIdx);
          if (el.textContent !== want) el.textContent = want;
        } else if (kind === 'component') {
          aliveComponents.add(id);
        } else if (kind === 'glossary') {
          aliveGlossary.add(id);
        }
      }
      for (const id of [...imagesRef.current.keys()]) {
        if (!aliveImages.has(id)) imagesRef.current.delete(id);
      }
      for (const id of [...componentsRef.current.keys()]) {
        if (!aliveComponents.has(id)) componentsRef.current.delete(id);
      }
      for (const id of [...glossaryRef.current.keys()]) {
        if (!aliveGlossary.has(id)) glossaryRef.current.delete(id);
      }
      if (lastAutoBadgeIdRef.current && !aliveComponents.has(lastAutoBadgeIdRef.current)) {
        lastAutoBadgeIdRef.current = null;
      }

      const tokens = readTokens();
      const nextPreviews = imagePreviews(tokens);
      setPreviews((prev) => (samePreviews(prev, nextPreviews) ? prev : nextPreviews));
      const nextEmpty = isTokensEmpty(tokens);
      setEmpty(nextEmpty);
      onEmptyChange?.(nextEmpty);
    }, [onEmptyChange, readTokens]);

    /** Removing a thumbnail removes its `[Image #n]` badge too, so the two never disagree. */
    const removeImage = useCallback(
      (id: string) => {
        editorRef.current?.querySelector(`[${BADGE_ID_ATTR}="${id}"]`)?.remove();
        committedByUserRef.current = true;
        syncState();
        editorRef.current?.focus();
      },
      [syncState],
    );

    const readSlashBeforeCaret = useCallback(() => {
      if (!onSlashText) return;
      const root = editorRef.current;
      const sel = window.getSelection();
      if (!root || !sel || sel.rangeCount === 0 || !sel.isCollapsed) {
        onSlashText(null);
        return;
      }
      const { startContainer, startOffset } = sel.getRangeAt(0);
      if (startContainer.nodeType !== Node.TEXT_NODE || !root.contains(startContainer)) {
        onSlashText(null);
        return;
      }
      onSlashText((startContainer.textContent ?? '').slice(0, startOffset));
    }, [onSlashText]);

    const insertNodeAtCaret = useCallback((node: Node, ensureTrailingSpace = true) => {
      const root = editorRef.current;
      if (!root) return;
      const sel = window.getSelection();
      if (sel && sel.rangeCount > 0 && root.contains(sel.getRangeAt(0).startContainer)) {
        const range = sel.getRangeAt(0);
        range.deleteContents();
        range.insertNode(node);
        if (ensureTrailingSpace) {
          const space = document.createTextNode(' ');
          node.parentNode?.insertBefore(space, node.nextSibling);
          placeCaretAfter(space);
        } else {
          placeCaretAfter(node);
        }
      } else {
        root.appendChild(node);
        if (ensureTrailingSpace) {
          const space = document.createTextNode(' ');
          root.appendChild(space);
        }
      }
    }, []);

    const addImageFiles = useCallback(
      (files: File[]) => {
        const currentCount = imagesRef.current.size;
        const room = MAX_CHAT_IMAGES - currentCount;
        if (room <= 0) {
          toast(`Up to ${MAX_CHAT_IMAGES} images per message`, 'error');
          return;
        }
        Promise.all(files.slice(0, room).map(toChatImage))
          .then((added) => {
            const root = editorRef.current;
            if (!root) return;
            for (const img of added) {
              const id = nextBadgeId('img');
              imagesRef.current.set(id, img);
              const badge = createBadgeSpan('image', id, formatImageBadgeLabel(imagesRef.current.size));
              insertNodeAtCaret(badge, true);
            }
            committedByUserRef.current = true;
            syncState();
          })
          .catch((err: Error) => toast(`Could not read the image: ${err.message}`, 'error'));
      },
      [insertNodeAtCaret, syncState],
    );

    const applyComponentSelection = useCallback(
      (nodeIds: string[], names: string[]) => {
        const root = editorRef.current;
        if (!root || nodeIds.length === 0) return;
        const label = formatComponentBadgeLabel(names);
        if (!label) return;
        const title = `Component: ${names.join(', ')}`;

        if (shouldReplaceAutoComponentBadge(lastAutoBadgeIdRef.current, committedByUserRef.current)) {
          const existing = root.querySelector<HTMLSpanElement>(`[${BADGE_ID_ATTR}="${lastAutoBadgeIdRef.current}"]`);
          if (existing) {
            const id = lastAutoBadgeIdRef.current!;
            componentsRef.current.set(id, { nodeIds: [...nodeIds], label });
            existing.textContent = label;
            existing.title = title;
            syncState();
            return;
          }
        }

        const id = nextBadgeId('cmp');
        componentsRef.current.set(id, { nodeIds: [...nodeIds], label });
        const badge = createBadgeSpan('component', id, label, title);
        // Append inline without stealing focus from the canvas so clicking another component replaces it.
        const last = root.lastChild;
        if (last && last.nodeType === Node.TEXT_NODE && !(last.textContent ?? '').endsWith(' ')) {
          root.appendChild(document.createTextNode(' '));
        }
        root.appendChild(badge);
        root.appendChild(document.createTextNode(' '));
        lastAutoBadgeIdRef.current = id;
        committedByUserRef.current = false;
        syncState();
      },
      [syncState],
    );

    const insertGlossaryEntries = useCallback(
      (entries: GlossaryEntry[], expandMode: GlossaryExpandMode) => {
        const root = editorRef.current;
        if (!root || entries.length === 0) return;
        for (const entry of entries) {
          const id = nextBadgeId('gls');
          const label = formatGlossaryBadgeLabel(entry);
          glossaryRef.current.set(id, { entry, label, expandMode });
          const badge = createBadgeSpan('glossary', id, label, entry.short);
          insertNodeAtCaret(badge, true);
        }
        committedByUserRef.current = true;
        syncState();
        root.focus();
        placeCaretAtEnd(root);
      },
      [insertNodeAtCaret, syncState],
    );

    useImperativeHandle(
      ref,
      () => ({
        focus: () => {
          const root = editorRef.current;
          if (!root) return;
          root.focus();
          placeCaretAtEnd(root);
        },
        clear: () => {
          const root = editorRef.current;
          if (root) root.innerHTML = '';
          imagesRef.current.clear();
          componentsRef.current.clear();
          glossaryRef.current.clear();
          lastAutoBadgeIdRef.current = null;
          committedByUserRef.current = false;
          setEmpty(true);
          setPreviews([]);
          onEmptyChange?.(true);
          onSlashText?.(null);
        },
        setPlainText: (text: string) => {
          const root = editorRef.current;
          if (!root) return;
          root.innerHTML = '';
          imagesRef.current.clear();
          componentsRef.current.clear();
          glossaryRef.current.clear();
          lastAutoBadgeIdRef.current = null;
          committedByUserRef.current = true;
          if (text) root.appendChild(document.createTextNode(text));
          syncState();
        },
        applyComponentSelection,
        insertGlossaryEntries,
        addImageFiles,
        pickSlash: (start: number, end: number, name: string) => {
          const sel = window.getSelection();
          if (!sel || sel.rangeCount === 0) return;
          const { startContainer } = sel.getRangeAt(0);
          if (startContainer.nodeType !== Node.TEXT_NODE) return;
          const text = startContainer.textContent ?? '';
          const inserted = `/${name} `;
          startContainer.textContent = `${text.slice(0, start)}${inserted}${text.slice(end)}`;
          const nextPos = start + inserted.length;
          const r = document.createRange();
          r.setStart(startContainer, nextPos);
          r.collapse(true);
          sel.removeAllRanges();
          sel.addRange(r);
          committedByUserRef.current = true;
          onSlashText?.(null);
          syncState();
        },
        serialize: () => serializeComposerTokens(readTokens()),
        isEmpty: () => isTokensEmpty(readTokens()),
      }),
      [
        addImageFiles,
        applyComponentSelection,
        insertGlossaryEntries,
        onEmptyChange,
        onSlashText,
        readTokens,
        syncState,
      ],
    );

    useEffect(() => {
      syncState();
    }, [syncState]);

    const handleKeyDown = (e: React.KeyboardEvent<HTMLDivElement>) => {
      e.stopPropagation();
      if (onKeyDown?.(e)) return;

      const root = editorRef.current;
      if (!root) return;

      if (e.key === 'Backspace') {
        const target = badgeBeforeCaret(root);
        if (target) {
          e.preventDefault();
          target.remove();
          committedByUserRef.current = true;
          syncState();
          readSlashBeforeCaret();
          return;
        }
      } else if (e.key === 'Delete') {
        const target = badgeAfterCaret(root);
        if (target) {
          e.preventDefault();
          target.remove();
          committedByUserRef.current = true;
          syncState();
          readSlashBeforeCaret();
          return;
        }
      }

      if (e.key === 'Enter' && !e.shiftKey) {
        e.preventDefault();
        onSubmit?.(e.ctrlKey || e.metaKey);
        return;
      }

      // Any typed character (including comma, space, letter, digit, symbol) commits the previous auto badge.
      if (e.key.length === 1 || e.key === 'Enter' || e.key === 'Backspace' || e.key === 'Delete') {
        committedByUserRef.current = true;
      }
    };

    const handlePaste = (e: React.ClipboardEvent<HTMLDivElement>) => {
      const files = imageFiles(e.clipboardData);
      if (files.length > 0) {
        e.preventDefault();
        addImageFiles(files);
        return;
      }
      // Paste plain text only so external HTML never leaks into the composer.
      const text = e.clipboardData.getData('text/plain');
      if (text) {
        e.preventDefault();
        document.execCommand('insertText', false, text);
        committedByUserRef.current = true;
        syncState();
        readSlashBeforeCaret();
      }
    };

    return (
      <div className={cn('relative min-h-[60px] w-full', className)}>
        <ImagePreviews items={previews} onRemove={removeImage} />
        <div className="relative">
        {empty && (
          <div className="pointer-events-none absolute inset-x-1.5 top-1 select-none text-[12.5px] leading-relaxed text-fg-subtle">
            {placeholder}
          </div>
        )}
        <div
          ref={editorRef}
          contentEditable
          suppressContentEditableWarning
          role="textbox"
          aria-multiline="true"
          aria-label={placeholder}
          onInput={() => {
            committedByUserRef.current = true;
            syncState();
            readSlashBeforeCaret();
          }}
          onMouseDown={() => {
            committedByUserRef.current = true;
          }}
          onClick={() => {
            committedByUserRef.current = true;
            readSlashBeforeCaret();
          }}
          onFocus={() => {
            onFocus?.();
          }}
          onBlur={() => {
            onBlur?.();
          }}
          onKeyDown={handleKeyDown}
          onPaste={handlePaste}
          className="block max-h-48 min-h-[60px] w-full overflow-y-auto whitespace-pre-wrap break-words bg-transparent px-1.5 py-1 text-[12.5px] leading-relaxed text-fg outline-none"
        />
        </div>
      </div>
    );
  },
);
