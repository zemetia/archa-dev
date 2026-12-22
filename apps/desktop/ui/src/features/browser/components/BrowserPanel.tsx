import { Button, Panel } from '@archa/ui-kit';
import { useBrowser } from '../hooks/useBrowser';
import { useBrowserSlot } from '../hooks/useBrowserSlot';

/**
 * The in-app browser. The page itself is a native WebView2 view (shared persistent profile across tabs,
 * windows, and restarts) placed over the dashed slot below. Anything React draws over it, such as the
 * menu, first swaps the view for a still image of it (airspace workaround).
 */
export function BrowserPanel() {
  const b = useBrowser();
  const slotRef = useBrowserSlot(!b.menuOpen);
  const activeTab = b.view.tabs.find((t) => t.id === b.view.activeId) ?? null;
  const canGoBack = activeTab?.canGoBack ?? false;
  const canGoForward = activeTab?.canGoForward ?? false;
  return (
    <Panel title="Browser">
      {/* Tab strip */}
      <div className="mb-2 flex items-center gap-1 overflow-x-auto border-b border-line pb-1.5">
        {b.view.tabs.map((tab) => (
          <div
            key={tab.id}
            className={`flex max-w-44 items-center gap-1 rounded-md border px-2 py-0.5 text-xs ${
              tab.id === b.view.activeId
                ? 'border-accent bg-surface font-medium text-ink'
                : 'border-line bg-surface-muted text-ink-muted'
            }`}
          >
            <button
              type="button"
              onClick={() => void b.runUi('switch', tab.id)}
              className="truncate"
            >
              {tab.title || tab.url || 'New tab'}
            </button>
            <button
              type="button"
              aria-label={`Close ${tab.title || 'tab'}`}
              onClick={() => void b.runUi('close', tab.id)}
              className="ml-1 text-ink-muted hover:text-ink"
            >
              ×
            </button>
          </div>
        ))}
        <Button onClick={() => void b.runUi('new')}>+</Button>
      </div>

      {/* Navigation bar */}
      <div className="flex gap-1.5">
        <Button disabled={!canGoBack} onClick={() => void b.runUi('back')}>
          ←
        </Button>
        <Button disabled={!canGoForward} onClick={() => void b.runUi('forward')}>
          →
        </Button>
        <Button onClick={() => void b.runUi('reload')}>↻</Button>
        <input
          className="flex-1 rounded-lg border border-line px-3 py-1 text-sm"
          aria-label="Address"
          value={b.url}
          onChange={(e) => b.setUrl(e.target.value)}
          onKeyDown={(e) => e.key === 'Enter' && void b.go()}
        />
        <Button onClick={() => void b.go()}>Go</Button>
        <Button disabled={b.capturing} onClick={() => void b.capture()}>
          {b.capturing ? 'Capturing…' : 'Capture'}
        </Button>
        <div className="relative">
          <Button onClick={() => (b.menuOpen ? b.closeMenu() : void b.openMenu())}>Menu</Button>
          {b.menuOpen && (
            <ul
              data-testid="browser-menu"
              className="absolute right-0 z-50 mt-1 w-48 rounded-lg border border-line bg-surface p-2 text-sm shadow-lg"
            >
              <li>
                <button
                  type="button"
                  className="w-full rounded px-2 py-1 text-left hover:bg-surface-muted"
                  onClick={() => {
                    b.closeMenu();
                    void b.runUi('back');
                  }}
                >
                  Back
                </button>
              </li>
              <li>
                <button
                  type="button"
                  className="w-full rounded px-2 py-1 text-left hover:bg-surface-muted"
                  onClick={() => {
                    b.closeMenu();
                    void b.runUi('forward');
                  }}
                >
                  Forward
                </button>
              </li>
              <li>
                <button
                  type="button"
                  className="w-full rounded px-2 py-1 text-left hover:bg-surface-muted"
                  onClick={() => {
                    b.closeMenu();
                    void b.runUi('reload');
                  }}
                >
                  Reload
                </button>
              </li>
              <li>
                <button
                  type="button"
                  className="w-full rounded px-2 py-1 text-left hover:bg-surface-muted"
                  onClick={() => {
                    b.closeMenu();
                    void b.runUi('new');
                  }}
                >
                  New tab
                </button>
              </li>
              <li>
                <button
                  type="button"
                  className="w-full rounded px-2 py-1 text-left hover:bg-surface-muted"
                  onClick={() => {
                    b.closeMenu();
                    void b.runUi('devtools');
                  }}
                >
                  DevTools
                </button>
              </li>
            </ul>
          )}
        </div>
      </div>
      {b.error && <p className="mt-2 text-xs text-danger">{b.error}</p>}
      {b.captureNote && <p className="mt-2 text-xs text-ink-muted">{b.captureNote}</p>}
      <div
        ref={slotRef}
        data-browser-slot
        className="relative mt-3 h-[28rem] rounded-lg border border-dashed border-line"
      >
        {b.still && (
          <img
            src={b.still}
            alt="Browser view while the menu is open"
            className="size-full object-fill"
          />
        )}
      </div>
    </Panel>
  );
}
