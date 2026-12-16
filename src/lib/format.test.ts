import { describe, expect, it } from "vitest";
import { downloadAmounts } from "./format";

const units = { gb: "GB", mb: "MB" };

describe("downloadAmounts", () => {
  it("should count in MB when what is left to download is under 1 GB", () => {
    // Arrange: Whisper already installed, only the two speaker models left.
    const total = 46_552_205;

    // Act
    const amounts = downloadAmounts(16_000_000, total, "en", units);

    // Assert
    expect(amounts).toEqual({ done: "16 MB", total: "47 MB" });
  });

  it("should count in GB when a Whisper model is part of the download", () => {
    // Arrange
    const total = 3_095_033_483 + 46_552_205;

    // Act
    const amounts = downloadAmounts(400_000_000, total, "en", units);

    // Assert
    expect(amounts).toEqual({ done: "0.4 GB", total: "3.1 GB" });
  });
});
