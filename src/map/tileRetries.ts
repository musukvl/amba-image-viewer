// A wrapped viewport can show several copies of the same tile. Share one
// retry budget and timer per URL, and never change the provider's cache key.
export class TileRetries {
  private failures = new Map<string, { attempts: number; timer?: ReturnType<typeof setTimeout> }>();

  constructor(private readonly retry: (url: string) => void) {}

  failed(url: string) {
    const state = this.failures.get(url) ?? { attempts: 0 };
    if (state.timer !== undefined || state.attempts >= 2) return;
    const delay = 1500 * 2 ** state.attempts + Math.random() * 400;
    state.timer = setTimeout(() => {
      state.timer = undefined;
      state.attempts++;
      this.retry(url);
    }, delay);
    this.failures.set(url, state);
  }

  clear(url: string) {
    clearTimeout(this.failures.get(url)?.timer);
    this.failures.delete(url);
  }

  retain(visible: Set<string>) {
    for (const url of this.failures.keys()) {
      if (!visible.has(url)) this.clear(url);
    }
  }

  retryNow() {
    for (const url of this.failures.keys()) {
      this.clear(url);
      this.retry(url);
    }
  }
}
