import { describe, expect, it } from "vitest";
import { FrameWatch } from "./log";

describe("FrameWatch", () => {
  it("should report a stall when no frame is drawn for five seconds while visible", () => {
    // Arrange
    const w = new FrameWatch();
    w.frame(0);

    // Act
    const message = w.tick(6000, true);

    // Assert
    expect(message).toBe("rendering stalled: no frame for 6 s");
  });

  it("should stay quiet while frames keep coming", () => {
    // Arrange
    const w = new FrameWatch();
    w.frame(0);
    w.frame(4000);

    // Act
    const message = w.tick(6000, true);

    // Assert
    expect(message).toBeNull();
  });

  it("should not report a stall while the window is hidden", () => {
    // Arrange
    const w = new FrameWatch();
    w.frame(0);

    // Act
    const message = w.tick(60_000, false);

    // Assert
    expect(message).toBeNull();
  });

  it("should report a stall once, then its end with its length", () => {
    // Arrange
    const w = new FrameWatch();
    w.frame(0);
    w.tick(6000, true);

    // Act
    const again = w.tick(11_000, true);
    w.frame(20_000);
    const resumed = w.tick(21_000, true);

    // Assert
    expect([again, resumed]).toEqual([null, "rendering resumed after 20 s"]);
  });
});
