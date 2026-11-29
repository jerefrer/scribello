import { describe, expect, it, vi } from "vitest";
import { bindMediaKeys, type MediaKeysTarget } from "./mediaSession";

/** A stand-in for navigator.mediaSession that records its handlers. */
function fakeSession() {
  const handlers = new Map<string, ((d: MediaSessionActionDetails) => void) | null>();
  const session = {
    setActionHandler: (action: string, handler: ((d: MediaSessionActionDetails) => void) | null) => {
      handlers.set(action, handler);
    },
  } as unknown as MediaKeysTarget;
  const press = (action: string) => handlers.get(action)?.({ action } as MediaSessionActionDetails);
  return { session, handlers, press };
}

describe("bindMediaKeys", () => {
  it("should skip back when the previous-track key is pressed", () => {
    const { session, press } = fakeSession();
    const skip = vi.fn();
    bindMediaKeys(session, skip, 5);
    press("previoustrack");
    expect(skip).toHaveBeenCalledWith(-5);
  });

  it("should skip forward when the next-track key is pressed", () => {
    const { session, press } = fakeSession();
    const skip = vi.fn();
    bindMediaKeys(session, skip, 5);
    press("nexttrack");
    expect(skip).toHaveBeenCalledWith(5);
  });

  it("should use the configured skip for seek commands whatever offset the system sends", () => {
    const { session, handlers } = fakeSession();
    const skip = vi.fn();
    bindMediaKeys(session, skip, 3);
    handlers.get("seekbackward")?.({ action: "seekbackward", seekOffset: 15 });
    handlers.get("seekforward")?.({ action: "seekforward", seekOffset: 15 });
    expect(skip.mock.calls).toEqual([[-3], [3]]);
  });

  it("should remove its handlers when released", () => {
    const { session, handlers } = fakeSession();
    const release = bindMediaKeys(session, vi.fn(), 5);
    release();
    expect([...handlers.values()].every((h) => h === null)).toBe(true);
  });

  it("should keep binding the other keys when the system rejects one action", () => {
    const handlers = new Map<string, unknown>();
    const session = {
      setActionHandler: (action: string, handler: unknown) => {
        if (action === "seekforward") throw new TypeError("unsupported");
        handlers.set(action, handler);
      },
    } as unknown as MediaKeysTarget;
    bindMediaKeys(session, vi.fn(), 5);
    expect(handlers.get("nexttrack")).toBeTypeOf("function");
  });
});
