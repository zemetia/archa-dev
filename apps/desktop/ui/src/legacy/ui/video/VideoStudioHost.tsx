import { useEffect } from 'react';
import { imageInput, place } from '../../lib/importers';
import { runAgentExport, startVideoExport, type VideoExportChoice } from '../../lib/video-export';
import { toast } from '../../lib/store';
import { ChatComposer, ChatThread } from '../ChatPanel';
import {
  VideoStudio,
  closeVideoStudio,
  openVideoStudio,
  onVideoChanged,
  renderPosterDataUrl,
  takeAgentExport,
  useStudioOpen,
  useStudioStore,
} from '../../../features/video-studio';

/*
 * Video AI (beta) mode: the studio fills the window over the canvas, with the app's own agent chat as its left panel
 * (so chat, models, skills and MCP tools are the ones already there). Closing returns to the canvas untouched.
 */

async function exportCurrent(choice: VideoExportChoice) {
  const project = useStudioStore.getState().project;
  if (!project) return toast('Open or create a video first', 'error');
  await startVideoExport(project, choice);
}

/** The animation as a poster image on the canvas (a playable animation node is not part of the beta). */
async function placeOnCanvas() {
  const project = useStudioStore.getState().project;
  if (!project) return toast('Open or create a video first', 'error');
  try {
    const src = await renderPosterDataUrl(project);
    const node = await imageInput(src, `${project.spec.name} (poster)`);
    await place(node, undefined, 'Place video poster');
    toast('Poster placed on the canvas');
  } catch (e) {
    toast(`Could not place the poster: ${(e as Error).message}`, 'error');
  }
}

/** Runs exports the agent asked for (`video_export`), whether or not the studio is open. */
export function VideoExportBridge() {
  useEffect(
    () =>
      onVideoChanged(({ id }) => {
        void takeAgentExport(id).then((intent) => {
          if (intent) void runAgentExport(intent);
        });
      }),
    [],
  );
  return null;
}

export function VideoStudioHost() {
  const open = useStudioOpen();
  // The studio follows the agent: a video it creates or edits opens here (the open one reloads by itself).
  useEffect(
    () =>
      onVideoChanged(({ id }) => {
        const studio = useStudioStore.getState();
        if (studio.project?.spec.id === id) return;
        openVideoStudio();
        void studio.openProject(id);
      }),
    [],
  );
  if (!open) return null;
  return (
    <div className="fixed inset-x-0 bottom-0 top-12 z-40 bg-app">
      <VideoStudio
        leftSlot={
          <div className="flex h-full min-h-0 flex-col gap-2">
            <div className="min-h-0 flex-1 overflow-y-auto">
              <ChatThread />
            </div>
            <ChatComposer />
          </div>
        }
        onExport={(choice) => void exportCurrent(choice)}
        onPlaceOnCanvas={() => void placeOnCanvas()}
        onClose={closeVideoStudio}
      />
    </div>
  );
}
