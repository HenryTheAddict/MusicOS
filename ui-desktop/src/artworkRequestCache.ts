export class ArtworkRequestCache<T> {
  private readonly pending = new Map<string, Promise<T>>();
  private readonly recent = new Map<string, Promise<T>>();

  constructor(private readonly limit: number) {}

  get(key: string, load: () => Promise<T>): Promise<T> {
    const cached = this.recent.get(key);
    if (cached) {
      this.recent.delete(key);
      this.recent.set(key, cached);
      return cached;
    }
    const inFlight = this.pending.get(key);
    if (inFlight) return inFlight;

    const request = load();
    this.pending.set(key, request);
    void request.then(() => {
      if (this.pending.get(key) !== request) return;
      this.pending.delete(key);
      this.recent.set(key, request);
      if (this.recent.size > this.limit) this.recent.delete(this.recent.keys().next().value!);
    }, () => {
      if (this.pending.get(key) === request) this.pending.delete(key);
    });
    return request;
  }

  clear() {
    this.pending.clear();
    this.recent.clear();
  }
}
