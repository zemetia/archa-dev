import type { VideoSummary } from '@archa/bindings';
import { useCallback, useEffect, useState } from 'react';
import { listVideos } from '../api/videoApi';

export interface VideoProjectsState {
  projects: VideoSummary[];
  loading: boolean;
  error: string | null;
  reload: () => Promise<void>;
}

/** Loads the list of saved video projects from the platform API. */
export function useVideoProjects(): VideoProjectsState {
  const [projects, setProjects] = useState<VideoSummary[]>([]);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);

  const reload = useCallback(async () => {
    setLoading(true);
    try {
      const rows = await listVideos();
      setProjects(rows);
      setError(null);
    } catch (err: unknown) {
      setError(err instanceof Error ? err.message : String(err));
    } finally {
      setLoading(false);
    }
  }, []);

  useEffect(() => {
    void reload();
  }, [reload]);

  return { projects, loading, error, reload };
}
