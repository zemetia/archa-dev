import { Button, Panel } from '@archa/ui-kit';
import { useBrowser } from '../hooks/useBrowser';
import { useBrowserSlot } from '../hooks/useBrowserSlot';

/**
 * The in-app browser. The page itself is a native webview that Rust places over the dashed slot below (a native view
 * always paints above HTML, "airspace"), so anything React draws over it, such as the menu, first swaps the view for a
 * still image of it.
 */
export function BrowserPanel() {
  const b = useBrowser();
  const slotRef = useBrowserSlot(!b.menuOpen);
  return (
    <Panel title="Browser">
      <div className="flex gap-2">
        <input
          className="flex-1 rounded-lg border border-line px-3 py-1 text-sm"
          aria-label="Address"
          value={b.url}
          onChange={(e) => b.setUrl(e.target.value)}
          onKeyDown={(e) => e.key === 'Enter' && void b.go()}
        />
        <Button onClick={() => void b.go()}>Go</Button>
        <div className="relative">
          <Button onClick={() => (b.menuOpen ? b.closeMenu() : void b.openMenu())}>Menu</Button>
          {b.menuOpen && (
            <ul
              data-testid="browser-menu"
              className="absolute right-0 z-50 mt-1 w-48 rounded-lg border border-line bg-surface p-2 text-sm shadow-lg"
            >
              <li className="px-2 py-1">Back</li>
              <li className="px-2 py-1">Reload</li>
              <li className="px-2 py-1">Clear data</li>
            </ul>
          )}
        </div>
      </div>
      {b.error && <p className="mt-2 text-xs text-danger">{b.error}</p>}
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
