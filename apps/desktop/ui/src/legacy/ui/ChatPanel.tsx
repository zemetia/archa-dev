import { ChatComposer as Composer, ChatThread as Thread } from './agent-chat';

let focusComposer: (() => void) | null = null;

export function ChatThread() {
  return <Thread onFocusComposer={() => focusComposer?.()} />;
}

export function ChatComposer() {
  return (
    <Composer
      registerFocus={(fn) => {
        focusComposer = fn;
      }}
    />
  );
}
