// Windows cannot reliably replace a destination while a source read is in flight.
// Queue only the read of compressed bytes. Displaying the resulting image takes no lease.
export class ViewerReads {
  private readonly reads = new Set<Promise<unknown>>();
  private writes = Promise.resolve();

  async read<T>(read: () => Promise<T>): Promise<T> {
    const pending = this.writes.then(read);
    this.reads.add(pending);
    try {
      return await pending;
    } finally {
      this.reads.delete(pending);
    }
  }

  change<T>(write: () => Promise<T>): Promise<T> {
    // Take a snapshot before admitting new reads so they cannot starve this write.
    const pending = Promise.allSettled([this.writes, ...this.reads]).then(write);
    this.writes = pending.then(() => {}, () => {});
    return pending;
  }
}

export const viewerReads = new ViewerReads();
