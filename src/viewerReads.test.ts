import { describe, expect, it } from "vitest";
import { ViewerReads } from "../electron/viewer-reads";

describe("viewer file access", () => {
  it("finishes open reads before a change, then admits new reads", async () => {
    const access = new ViewerReads();
    const events: string[] = [];
    let release!: () => void;
    const wait = new Promise<void>((resolve) => { release = resolve; });
    const active = access.read(async () => {
      events.push("open");
      await wait;
      events.push("close");
    });
    const update = access.change(async () => { events.push("replace"); });
    const next = access.read(async () => { events.push("refresh"); });
    await Promise.resolve();
    expect(events).toEqual(["open"]);
    release();
    await Promise.all([active, update, next]);
    expect(events).toEqual(["open", "close", "replace", "refresh"]);
  });

  it("releases access after cancelled reads and failed writes", async () => {
    const access = new ViewerReads();
    const read = access.read(async () => { throw Error("cancelled"); });
    const write = access.change(async () => { throw Error("read-only"); });
    const next = access.read(async () => "ready");
    await expect(read).rejects.toThrow("cancelled");
    await expect(write).rejects.toThrow("read-only");
    await expect(next).resolves.toBe("ready");
  });
});
