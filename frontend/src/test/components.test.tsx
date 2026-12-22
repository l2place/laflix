import { describe, expect, it, vi, afterEach } from 'vitest';
import { render, screen, fireEvent, waitFor } from '@testing-library/react';
import { MemoryRouter } from 'react-router-dom';
import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import type { ReactNode } from 'react';
import { Logo, LogoMark, LogoWordmark } from '@/components/brand/Logo';
import { Button } from '@/components/ui/Button';
import { Toggle } from '@/components/ui/Toggle';
import { Tabs } from '@/components/ui/Tabs';
import { PosterCard } from '@/components/media/PosterCard';
import { MediaRow } from '@/components/media/MediaRow';
import { EmptyState, ErrorState } from '@/components/ui/States';
import { api } from '@/lib/api';
import { useUiStore } from '@/stores/uiStore';
import type { MediaSummary } from '@/types/api';

function wrap(ui: ReactNode) {
  const client = new QueryClient({ defaultOptions: { queries: { retry: false }, mutations: { retry: false } } });
  return render(
    <QueryClientProvider client={client}>
      <MemoryRouter>{ui}</MemoryRouter>
    </QueryClientProvider>,
  );
}

const movie: MediaSummary = {
  id: 'tt0816692',
  type: 'movie',
  name: 'Interstellar',
  poster: 'https://images.metahub.space/poster/medium/tt0816692/img',
  background: 'https://images.metahub.space/background/large/tt0816692/img',
  logo: null,
  year: '2014',
  releaseInfo: '2014',
  imdbRating: 8.7,
  genres: ['Adventure', 'Sci-Fi'],
  description: 'A team of explorers travels through a wormhole in space.',
  runtime: '169 min',
  addonId: 'com.linvo.cinemeta',
  catalogId: 'top',
  inWatchlist: false,
  isFavorite: false,
  watched: false,
  progress: null,
};

afterEach(() => {
  useUiStore.setState({ showTitlesOnCards: true, toasts: [] });
});

describe('brand', () => {
  it('renders the mark, wordmark and combined logo with accessible labels', () => {
    const { container, unmount } = render(<Logo />);
    expect(screen.getByLabelText('LAFLIX mark')).toBeInTheDocument();
    expect(screen.getAllByLabelText('LAFLIX').length).toBeGreaterThanOrEqual(1);
    // Custom wordmark is vector paths, not font-rendered text.
    expect(container.querySelectorAll('svg path').length).toBeGreaterThanOrEqual(6);
    unmount();
    const wordmark = render(<LogoWordmark tone="red" />);
    expect(wordmark.getByLabelText('LAFLIX')).toBeInTheDocument();
    wordmark.unmount();
    const mark = render(<LogoMark />);
    expect(mark.getByLabelText('LAFLIX mark')).toBeInTheDocument();
  });
});

describe('buttons and controls', () => {
  it('shows a disabled loading state', () => {
    render(<Button loading>Save</Button>);
    const button = screen.getByRole('button', { name: /Save/ });
    expect(button).toBeDisabled();
  });

  it('fires onClick when enabled', () => {
    const onClick = vi.fn();
    render(<Button onClick={onClick}>Play</Button>);
    fireEvent.click(screen.getByRole('button', { name: 'Play' }));
    expect(onClick).toHaveBeenCalledTimes(1);
  });

  it('toggles the switch semantics', () => {
    const onChange = vi.fn();
    const { rerender } = render(<Toggle checked={false} onChange={onChange} label="Resume" />);
    const sw = screen.getByRole('switch', { name: 'Resume' });
    expect(sw).toHaveAttribute('aria-checked', 'false');
    fireEvent.click(sw);
    expect(onChange).toHaveBeenCalledWith(true);
    rerender(<Toggle checked onChange={onChange} label="Resume" />);
    expect(screen.getByRole('switch')).toHaveAttribute('aria-checked', 'true');
  });

  it('switches tabs', () => {
    const onChange = vi.fn();
    render(
      <Tabs
        value="a"
        onChange={onChange}
        items={[
          { value: 'a', label: 'Installed', count: 2 },
          { value: 'b', label: 'Browse' },
        ]}
      />,
    );
    expect(screen.getByRole('tab', { name: /Installed/ })).toHaveAttribute('aria-selected', 'true');
    fireEvent.click(screen.getByRole('tab', { name: 'Browse' }));
    expect(onChange).toHaveBeenCalledWith('b');
  });
});

describe('poster card', () => {
  it('renders poster, rating, metadata and detail link', () => {
    const { container } = wrap(<PosterCard media={movie} />);
    const link = screen.getByRole('link', { name: 'Interstellar (2014)' });
    expect(link).toHaveAttribute('href', '/details/movie/tt0816692');
    expect(screen.getByText('8.7')).toBeInTheDocument();
    expect(screen.getByText('Sci-Fi')).toBeInTheDocument();
    expect(screen.getByRole('button', { name: 'Add to watchlist' })).toBeInTheDocument();
    const img = container.querySelector('img[alt="Interstellar"]');
    expect(img).not.toBeNull();
    expect(img).toHaveAttribute('loading', 'lazy');
  });

  it('shows progress percent and watched badge', () => {
    wrap(
      <PosterCard
        media={{
          ...movie,
          watched: true,
          progress: {
            positionSeconds: 4000,
            durationSeconds: 6000,
            percentage: 0.67,
            episodeId: null,
            season: null,
            episode: null,
            updatedAt: new Date().toISOString(),
          },
        }}
      />,
    );
    expect(screen.getByText('67%')).toBeInTheDocument();
    expect(screen.getByTitle('Watched')).toBeInTheDocument();
  });

  it('adds the title to the watchlist when the quick action is clicked', async () => {
    const spy = vi.spyOn(api.library, 'addWatchlist').mockResolvedValue({ added: true });
    wrap(<PosterCard media={movie} />);
    fireEvent.click(screen.getByRole('button', { name: 'Add to watchlist' }));
    await waitFor(() => expect(spy).toHaveBeenCalledTimes(1));
    expect(spy.mock.calls[0]?.[0]).toMatchObject({ mediaId: 'tt0816692', type: 'movie', name: 'Interstellar' });
    await waitFor(() => expect(useUiStore.getState().toasts.some((t) => /watchlist/i.test(t.message))).toBe(true));
    spy.mockRestore();
  });

  it('hides card titles when the appearance setting is off', () => {
    useUiStore.setState({ showTitlesOnCards: false });
    const { container } = wrap(<PosterCard media={movie} />);
    // The caption link under the poster is omitted; the artwork fallback tile
    // and the accessible poster link remain.
    expect(container.querySelector('a[title="Interstellar"]')).toBeNull();
    expect(screen.getByRole('link', { name: 'Interstellar (2014)' })).toBeInTheDocument();
  });
});

describe('media rows and states', () => {
  it('renders a titled row with see-all link and all cards', () => {
    wrap(
      <MediaRow
        title="Trending Now"
        items={[movie, { ...movie, id: 'tt1160419', name: 'Dune' }]}
        layout="poster"
        seeAllHref="/discover?type=movie"
      />,
    );
    expect(screen.getByRole('heading', { name: 'Trending Now' })).toBeInTheDocument();
    expect(screen.getByRole('link', { name: /See all/ })).toHaveAttribute('href', '/discover?type=movie');
    expect(screen.getAllByRole('listitem')).toHaveLength(2);
  });

  it('renders nothing for empty rows', () => {
    const { container } = wrap(<MediaRow title="Continue Watching" items={[]} layout="continue" />);
    expect(container).toBeEmptyDOMElement();
  });

  it('shows empty and error states', () => {
    const retry = vi.fn();
    render(<EmptyState title="Nothing here yet" description="Add titles to get started." />);
    expect(screen.getByText('Nothing here yet')).toBeInTheDocument();
    render(<ErrorState message="Network down" onRetry={retry} />);
    expect(screen.getByRole('alert')).toHaveTextContent('Network down');
    fireEvent.click(screen.getByRole('button', { name: /Try again/ }));
    expect(retry).toHaveBeenCalled();
  });
});
