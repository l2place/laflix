import { useQuery } from '@tanstack/react-query';
import { api } from '@/lib/api';
import { WEBPLAYER_KEY } from '@/hooks/usePlayer';
import MpvPlayerPage from './MpvPlayerPage';
import WebPlayerPage from './WebPlayerPage';

/**
 * Player route. The embedded (in-window) session takes priority; when none is
 * active the existing mpv-backed player UI renders (external engine option).
 */
export default function PlayerPage() {
  const webQuery = useQuery({
    queryKey: WEBPLAYER_KEY,
    queryFn: api.webplayer.state,
    refetchInterval: (query) => (query.state.data ? 700 : 1500),
    staleTime: 0,
    retry: 0,
  });

  const session = webQuery.data ?? null;
  if (session) return <WebPlayerPage session={session} />;
  return <MpvPlayerPage />;
}
