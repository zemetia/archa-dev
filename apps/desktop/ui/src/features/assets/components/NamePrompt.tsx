import { type FormEvent, useEffect, useRef, useState } from 'react';

export interface NamePromptProps {
  title: string;
  initial?: string;
  placeholder?: string;
  confirmLabel?: string;
  validate: (value: string) => string | null;
  onSubmit: (value: string) => void;
  onCancel: () => void;
}

export function NamePrompt({
  title,
  initial = '',
  placeholder,
  confirmLabel = 'OK',
  validate,
  onSubmit,
  onCancel,
}: NamePromptProps) {
  const [value, setValue] = useState(initial);
  const [touched, setTouched] = useState(false);
  const inputRef = useRef<HTMLInputElement | null>(null);
  const error = validate(value);

  useEffect(() => {
    inputRef.current?.focus();
    inputRef.current?.select();
  }, []);

  useEffect(() => {
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key === 'Escape') {
        event.stopPropagation();
        onCancel();
      }
    };
    window.addEventListener('keydown', onKeyDown);
    return () => window.removeEventListener('keydown', onKeyDown);
  }, [onCancel]);

  const handleSubmit = (event: FormEvent<HTMLFormElement>) => {
    event.preventDefault();
    setTouched(true);
    if (error) return;
    onSubmit(value.trim());
  };

  return (
    <div
      className="fixed inset-0 z-50 flex items-center justify-center bg-black/50 p-4"
      role="presentation"
    >
      <dialog
        open
        aria-label={title}
        className="static m-0 w-full max-w-xs rounded-xl border border-line bg-panel p-4 text-fg shadow-xl"
      >
        <form onSubmit={handleSubmit} className="flex flex-col gap-3">
          <h2 className="text-[12px] font-semibold text-fg">{title}</h2>
          <div className="flex flex-col gap-1">
            <input
              ref={inputRef}
              type="text"
              value={value}
              placeholder={placeholder}
              aria-label={title}
              aria-invalid={touched && Boolean(error)}
              onChange={(event) => {
                setValue(event.target.value);
                if (!touched) setTouched(true);
              }}
              className="h-8 w-full rounded-lg border border-line bg-panel-2 px-2.5 text-[12px] text-fg outline-none focus:border-accent"
            />
            {touched && error && (
              <p role="alert" className="text-[11px] text-red-400">
                {error}
              </p>
            )}
          </div>
          <div className="flex items-center justify-end gap-2">
            <button
              type="button"
              onClick={onCancel}
              className="h-7 rounded-lg border border-line bg-panel-2 px-3 text-[11px] text-fg-muted transition-colors hover:bg-panel-3 hover:text-fg"
            >
              Cancel
            </button>
            <button
              type="submit"
              disabled={Boolean(error)}
              className="h-7 rounded-lg bg-accent px-3 text-[11px] font-medium text-white transition-opacity hover:opacity-90 disabled:pointer-events-none disabled:opacity-40"
            >
              {confirmLabel}
            </button>
          </div>
        </form>
      </dialog>
    </div>
  );
}
