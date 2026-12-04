import { afterEach, beforeEach, describe, expect, it } from 'vitest';
import { createElement } from 'react';
import { renderToStaticMarkup } from 'react-dom/server';
import { useStore } from '../src/renderer/lib/store';
import { ChatThread } from '../src/renderer/ui/ChatPanel';

/* Immediate client-side "Starting…" status line before the model emits its first event. */

const html = (el: Parameters<typeof renderToStaticMarkup>[0]) => {
  Object.assign(useStore.getInitialState(), useStore.getState());
  return renderToStaticMarkup(el).replace(/<!-- -->/g, '');
};

function resetChat() {
  useStore.setState({
    activeDocId: 'doc-1',
    chatThread: 'thread-1',
    chat: [],
    activity: [],
    runs: {},
    agents: [],
    chatLive: {},
    chatThinking: {},
    showThinking: true,
    chatMode: 'chat',
  });
}

describe('ChatThread immediate status line', () => {
  beforeEach(resetChat);
  afterEach(resetChat);

  it('shows Starting with the task size as soon as a turn starts, then switches once output arrives', () => {
    useStore.setState({
      chat: [{ id: 'm0', docId: 'doc-1', runId: 'run-1', threadId: 'thread-1', role: 'user', agent: 'agy', persona: 'Sunny Koi', text: 'Design a landing page', ts: 1000 }],
      runs: { 'run-1': { runId: 'run-1', docId: 'doc-1', threadId: 'thread-1', agent: 'agy', persona: 'Sunny Koi', status: 'running', startedAt: Date.now(), size: 'page' } },
    });
    const before = html(createElement(ChatThread));
    expect(before).toContain('Starting · full page…');
    expect(before).not.toContain('Sunny Koi is working on the canvas…');

    useStore.setState({
      chat: [
        { id: 'm0', docId: 'doc-1', runId: 'run-1', threadId: 'thread-1', role: 'user', agent: 'agy', persona: 'Sunny Koi', text: 'Design a landing page', ts: 1000 },
        { id: 'm1', docId: 'doc-1', runId: 'run-1', threadId: 'thread-1', role: 'agent', agent: 'agy', persona: 'Sunny Koi', text: 'Building the landing page.', ts: 2000 },
      ],
    });
    const after = html(createElement(ChatThread));
    expect(after).not.toContain('Starting · full page…');
    expect(after).toContain('Sunny Koi is working on the canvas…');
  });
});
