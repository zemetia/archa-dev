import { routes, useRoute } from '../app/router';
import { ExportToasts } from '../features/export';

export function MainWindow() {
  const active = useRoute();
  return (
    <div className="flex h-full">
      <nav className="flex w-44 flex-col gap-1 border-r border-line bg-surface p-3">
        <div className="mb-3 text-sm font-semibold text-accent">ArchaDev Beta</div>
        {routes.map((r) => (
          <a
            key={r.path}
            href={`#${r.path}`}
            className={`rounded-lg px-3 py-1.5 text-sm ${r.path === active.path ? 'bg-accent text-white' : 'text-ink-muted hover:bg-surface-muted'}`}
          >
            {r.label}
          </a>
        ))}
      </nav>
      <main className="flex-1 overflow-auto p-6">{active.element()}</main>
      <ExportToasts />
    </div>
  );
}
