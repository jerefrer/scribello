import { describe, expect, it } from "vitest";
import { readFlag, writeFlag } from "./storedFlag";

/** A Storage that only keeps strings, like the browser's. */
function memoryStorage(): Storage {
  const m = new Map<string, string>();
  return {
    getItem: (k) => m.get(k) ?? null,
    setItem: (k, v) => void m.set(k, String(v)),
    removeItem: (k) => void m.delete(k),
    clear: () => m.clear(),
    key: (i) => [...m.keys()][i] ?? null,
    get length() {
      return m.size;
    },
  };
}

describe("stored flags", () => {
  it("should be off when nothing was saved yet", () => {
    // Act
    const on = readFlag("video", memoryStorage());

    // Assert
    expect(on).toBe(false);
  });

  it("should read back what was saved", () => {
    // Arrange
    const s = memoryStorage();

    // Act
    writeFlag("video", true, s);

    // Assert
    expect(readFlag("video", s)).toBe(true);
  });

  it("should be off when storage refuses access", () => {
    // Arrange
    const broken = {
      getItem: () => {
        throw new Error("denied");
      },
    } as unknown as Storage; // only getItem is reached

    // Act
    const on = readFlag("video", broken);

    // Assert
    expect(on).toBe(false);
  });
});
