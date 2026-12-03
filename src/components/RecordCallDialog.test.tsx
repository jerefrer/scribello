// @vitest-environment happy-dom

import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, describe, expect, it, vi, type Mock } from "vitest";
import type { CallSettings, MicInfo, Support, TranslationTarget } from "../lib/api";
import { I18nProvider } from "../lib/i18n";

const backend = vi.hoisted(() => ({
  microphones: [] as MicInfo[],
  targets: [] as TranslationTarget[],
}));

vi.mock("../lib/api", () => ({
  api: {
    callMicrophones: async () => backend.microphones,
    translationTargets: async () => backend.targets,
  },
}));

import { RecordCallDialog, type CallChoice } from "./RecordCallDialog";

type OnStart = Mock<(choice: CallChoice, languages: string[]) => Promise<void>>;

const HEADPHONES = "Wear headphones: with speakers, your microphone records the call a second time.";

function calls(patch: Partial<CallSettings> = {}): CallSettings {
  return {
    recordMic: true,
    micId: null,
    captions: true,
    translateTo: null,
    shape: "bar",
    textSize: 20,
    showTranslation: true,
    window: null,
    ...patch,
  };
}

function renderDialog({
  support = { kind: "ready" },
  jobRunning = false,
  captionsModelMissing = false,
  settings = calls(),
  onStart = vi.fn(async (_choice: CallChoice, _languages: string[]) => {}),
}: {
  support?: Support;
  jobRunning?: boolean;
  captionsModelMissing?: boolean;
  settings?: CallSettings;
  onStart?: OnStart;
} = {}) {
  render(
    <I18nProvider lang="en">
      <RecordCallDialog
        open
        onClose={() => {}}
        support={support}
        jobRunning={jobRunning}
        captionsModelMissing={captionsModelMissing}
        calls={settings}
        defaultLanguages={[]}
        translationDownload={null}
        onDownloadTranslation={async () => true}
        onStart={onStart}
      />
    </I18nProvider>,
  );
  return { onStart };
}

afterEach(() => {
  cleanup();
  backend.microphones = [];
  backend.targets = [];
});

describe("RecordCallDialog", () => {
  it("should show the headphones hint only while the microphone is recorded", () => {
    // Arrange
    renderDialog({ settings: calls({ recordMic: true }) });
    expect(screen.getByText(HEADPHONES)).toBeTruthy();

    // Act
    fireEvent.click(screen.getByRole("button", { name: "No" }));

    // Assert
    expect(screen.queryByText(HEADPHONES)).toBeNull();
  });

  it("should disable Start and give the reason when calls cannot be recorded", () => {
    // Arrange + Act
    renderDialog({ support: { kind: "unsupported", reason: "macOS 14.4 or later is needed." } });

    // Assert
    const start = screen.getByRole("button", { name: "Start recording" });
    expect(start.hasAttribute("disabled")).toBe(true);
    expect(screen.getByText("Calls cannot be recorded on this computer: macOS 14.4 or later is needed.")).toBeTruthy();
  });

  it("should warn that a running transcription goes back in the queue", () => {
    // Arrange + Act
    renderDialog({ jobRunning: true });

    // Assert
    expect(
      screen.getByText(
        "A transcription is in progress. It will be put back in the queue so your call gets the full power of the computer.",
      ),
    ).toBeTruthy();
  });

  it("should not warn about the queue when no transcription is running", () => {
    // Arrange + Act
    renderDialog({ jobRunning: false });

    // Assert
    expect(screen.queryByText(/A transcription is in progress/)).toBeNull();
  });

  it("should say the call goes uncaptioned when the fast model is not downloaded", () => {
    // Arrange + Act
    renderDialog({ captionsModelMissing: true, settings: calls({ captions: true }) });

    // Assert
    expect(screen.getByText(/the call will be recorded without captions/)).toBeTruthy();
  });

  it("should say the call starts untranslated and start it so when the translation model is missing", async () => {
    // Arrange
    backend.targets = [{ code: "fr", name: "French", installed: false, size: 156_866_560 }];
    const { onStart } = renderDialog({ settings: calls({ translateTo: "fr" }) });
    await screen.findByText(/The translation model \(157 MB\) is not downloaded yet/);

    // Act
    fireEvent.click(screen.getByRole("button", { name: "Start recording" }));

    // Assert
    await waitFor(() => expect(onStart).toHaveBeenCalled());
    expect(onStart.mock.calls[0][0]).toMatchObject({ translateTo: null, captions: true, recordMic: true });
  });

  it("should translate the call when the chosen model is installed", async () => {
    // Arrange
    backend.targets = [{ code: "fr", name: "French", installed: true, size: 156_866_560 }];
    const { onStart } = renderDialog({ settings: calls({ translateTo: "fr" }) });
    await screen.findByRole("option", { name: "French" });

    // Act
    fireEvent.click(screen.getByRole("button", { name: "Start recording" }));

    // Assert
    await waitFor(() => expect(onStart).toHaveBeenCalled());
    expect(onStart.mock.calls[0][0]).toMatchObject({ translateTo: "fr" });
  });

  it("should point to the privacy settings when the recording cannot start", async () => {
    // Arrange
    const onStart: OnStart = vi.fn(async () => {
      throw "microphone access denied";
    });
    renderDialog({ onStart });

    // Act
    fireEvent.click(screen.getByRole("button", { name: "Start recording" }));

    // Assert
    expect(await screen.findByText("microphone access denied")).toBeTruthy();
    expect(screen.getByText(/System Settings › Privacy & Security/)).toBeTruthy();
  });
});
