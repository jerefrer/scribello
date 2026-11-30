import { describe, expect, it } from "vitest";
import { withLanguage } from "./state";

describe("withLanguage", () => {
  it("should keep every language in order of first detection when they alternate", () => {
    // Arrange
    const events = ["en", "fr", "en", "fr"];

    // Act
    const list = events.reduce<string[]>(withLanguage, []);

    // Assert
    expect(list).toEqual(["en", "fr"]);
  });
});
