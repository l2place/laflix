import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { ApiError, apiRequest, buildQuery, resetBootstrapCache, resolveBootstrap } from '@/lib/api';

function jsonResponse(body: unknown, status = 200): Response {
  return new Response(JSON.stringify(body), { status, headers: { 'Content-Type': 'application/json' } });
}

describe('API client bootstrap + requests', () => {
  beforeEach(() => {
    resetBootstrapCache();
    delete window.__LAFLIX_BOOTSTRAP__;
    delete (window as unknown as Record<string, unknown>).__TAURI_INTERNALS__;
    delete (window as unknown as Record<string, unknown>).LaflixAndroid;
  });

  afterEach(() => {
    vi.unstubAllGlobals();
    resetBootstrapCache();
  });

  it('prefers the injected window bootstrap object', async () => {
    window.__LAFLIX_BOOTSTRAP__ = { baseUrl: 'http://127.0.0.1:9999/', token: 'tok' };
    await expect(resolveBootstrap()).resolves.toEqual({ baseUrl: 'http://127.0.0.1:9999/', token: 'tok' });
  });

  it('uses the Tauri command when running inside the desktop shell', async () => {
    const invoke = vi.fn().mockResolvedValue({ baseUrl: 'http://127.0.0.1:5555/', token: 'tauri-token' });
    (window as unknown as Record<string, unknown>).__TAURI_INTERNALS__ = { invoke };
    await expect(resolveBootstrap()).resolves.toEqual({ baseUrl: 'http://127.0.0.1:5555', token: 'tauri-token' });
    expect(invoke).toHaveBeenCalledWith('api_bootstrap');
  });

  it('falls through when the Tauri invoke fails', async () => {
    (window as unknown as Record<string, unknown>).__TAURI_INTERNALS__ = {
      invoke: vi.fn().mockRejectedValue(new Error('unknown command')),
    };
    const fetchMock = vi.fn().mockResolvedValue(jsonResponse({ baseUrl: 'http://127.0.0.1:7777', token: 'dev-token' }));
    vi.stubGlobal('fetch', fetchMock);
    await expect(resolveBootstrap()).resolves.toEqual({ baseUrl: 'http://127.0.0.1:7777', token: 'dev-token' });
    expect(fetchMock).toHaveBeenCalledWith('/__laflix/bootstrap', { cache: 'no-store' });
  });

  it('uses the Android JS bridge and reports its error when the core is absent', async () => {
    const getBootstrap = vi.fn().mockReturnValue(JSON.stringify({ baseUrl: 'http://127.0.0.1:6000', token: 'android-token' }));
    (window as unknown as Record<string, unknown>).LaflixAndroid = { getBootstrap, getLastError: () => '' };
    await expect(resolveBootstrap()).resolves.toEqual({ baseUrl: 'http://127.0.0.1:6000', token: 'android-token' });

    resetBootstrapCache();
    delete window.__LAFLIX_BOOTSTRAP__;
    (window as unknown as Record<string, unknown>).LaflixAndroid = {
      getBootstrap: () => null,
      getLastError: () => 'Native core library is not bundled',
    };
    await expect(resolveBootstrap()).rejects.toMatchObject({ code: 'android_core_unavailable', status: 503 });
  });

  it('explains how to start the backend when the dev bootstrap is unavailable', async () => {
    vi.stubGlobal(
      'fetch',
      vi.fn().mockResolvedValue(jsonResponse({ error: { code: 'api_not_running', message: 'Start the local API first.' } }, 503)),
    );
    await expect(resolveBootstrap()).rejects.toMatchObject({ code: 'api_not_running', message: 'Start the local API first.' });
  });

  it('builds query strings skipping empty values', () => {
    expect(buildQuery({ a: 1, b: '', c: null, d: undefined, e: 'x y', f: false })).toBe('?a=1&e=x%20y&f=false');
    expect(buildQuery({})).toBe('');
    expect(buildQuery()).toBe('');
  });

  it('sends bearer auth and parses successful responses', async () => {
    window.__LAFLIX_BOOTSTRAP__ = { baseUrl: 'http://127.0.0.1:1234', token: 'secret' };
    const fetchMock = vi.fn().mockResolvedValue(jsonResponse({ ok: true }));
    vi.stubGlobal('fetch', fetchMock);
    const result = await apiRequest<{ ok: boolean }>('/api/test', { query: { q: 'matrix' } });
    expect(result).toEqual({ ok: true });
    const [url, init] = fetchMock.mock.calls[0] as [string, RequestInit];
    expect(url).toBe('http://127.0.0.1:1234/api/test?q=matrix');
    expect((init.headers as Record<string, string>).Authorization).toBe('Bearer secret');
    expect(init.method).toBe('GET');
  });

  it('maps API error responses to ApiError', async () => {
    window.__LAFLIX_BOOTSTRAP__ = { baseUrl: 'http://127.0.0.1:1234', token: 'secret' };
    vi.stubGlobal(
      'fetch',
      vi.fn().mockResolvedValue(
        jsonResponse({ error: { code: 'unavailable', message: 'mpv playback engine not found', status: 503 } }, 503),
      ),
    );
    const err = await apiRequest('/api/play', { method: 'POST', body: {} }).catch((e) => e);
    expect(err).toBeInstanceOf(ApiError);
    expect(err).toMatchObject({ code: 'unavailable', status: 503, message: 'mpv playback engine not found' });
  });

  it('maps network failures to a friendly ApiError', async () => {
    window.__LAFLIX_BOOTSTRAP__ = { baseUrl: 'http://127.0.0.1:1234', token: 'secret' };
    vi.stubGlobal('fetch', vi.fn().mockRejectedValue(new TypeError('Failed to fetch')));
    await expect(apiRequest('/api/home')).rejects.toMatchObject({ code: 'network_error', status: 0 });
  });
});
