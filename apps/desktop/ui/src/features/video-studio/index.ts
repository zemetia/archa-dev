export { VideoStudio, type VideoStudioProps } from './components/VideoStudio';
export { useStudioStore } from './state/studioStore';
export { closeVideoStudio, openVideoStudio, useStudioOpen } from './state/visibilityStore';
export { exportVideo, type VideoExportOptions } from './export/exportVideo';
export { renderPosterDataUrl } from './export/poster';
export {
  cancelVideoExport,
  getVideo,
  onVideoChanged,
  onVideoExportProgress,
  takeAgentExport,
} from './api/videoApi';
