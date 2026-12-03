// @vitest-environment happy-dom

import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import type { AppInfo, JobOptions, Meta } from "../lib/api";
import { I18nProvider } from "../lib/i18n";
import type { PendingCall } from "../state";

const call: Meta = {
  id: "call-1",
  title: "Call",
  audioPath: "/library/call-1/call.wav",
  createdAt: 0,
  status: "done",
  options: { languages: [], speakers: null, quality: "accurate", useGlossary: true },
  duration: 612,
  speakerNames: [],
  source: "call",
};

const app = vi.hoisted(() => ({
  pendingFiles: null as string[] | null,
  pendingCall: null as PendingCall | null,
  setPendingFiles: vi.fn(),
  setPendingCall: vi.fn(),
  submit: vi.fn(async (_paths: string[], _options: JobOptions) => {}),
  transcribeEntry: vi.fn(async (_id: string, _options: JobOptions) => {}),
}));

vi.mock("../lib/api", () => ({ AUDIO_EXTENSIONS: [], api: {} }));
vi.mock("../state", () => ({
  useApp: () => ({
    ...app,
    info,
    download: null,
    startDownload: async () => true,
    saveSettings: async () => {},
  }),
}));

const info: AppInfo = {
  installed: { accurate: true, fast: true, speakers: true },
  locale: "en-GB",
  settings: {
    quality: "accurate",
    languages: [],
    speakers: null,
    skipSeconds: 3,
    shortcutPlayPause: "",
    shortcutBack: "",
    shortcutForward: "",
    clickToSeek: true,
    uiLanguage: "en",
    autoUpdate: true,
    calls: {
      recordMic: true,
      micId: null,
      captions: true,
      translateTo: null,
      shape: "bar",
      textSize: 20,
      showTranslation: true,
      window: null,
    },
  },
};

import { NewTranscriptionDialog } from "./NewTranscriptionDialog";

function renderDialog() {
  render(
    <I18nProvider lang="en">
      <NewTranscriptionDialog />
    </I18nProvider>,
  );
}

afterEach(() => {
  cleanup();
  app.pendingFiles = null;
  app.pendingCall = null;
  vi.clearAllMocks();
});

describe("NewTranscriptionDialog", () => {
  it("should transcribe a recorded call in its own entry with the call's languages", async () => {
    // Arrange
    app.pendingCall = { entry: call, languages: ["fr"], hint: true };
    renderDialog();
    expect(screen.getByText("The full transcription is more accurate than the live captions and finds who is speaking.")).toBeTruthy();

    // Act
    fireEvent.click(screen.getByRole("button", { name: "Transcribe" }));

    // Assert
    await waitFor(() => expect(app.transcribeEntry).toHaveBeenCalled());
    expect(app.transcribeEntry.mock.calls[0][0]).toBe("call-1");
    expect(app.transcribeEntry.mock.calls[0][1]).toMatchObject({ languages: ["fr"] });
    expect(app.submit).not.toHaveBeenCalled();
    expect(app.setPendingCall).toHaveBeenCalledWith(null);
  });

  it("should keep dropped files first when a call ends while they are in the dialog", async () => {
    // Arrange
    app.pendingFiles = ["/music/interview.m4a"];
    app.pendingCall = { entry: call, languages: [], hint: true };
    renderDialog();
    expect(screen.getByText("interview.m4a")).toBeTruthy();

    // Act
    fireEvent.click(screen.getByRole("button", { name: "Transcribe" }));

    // Assert: the files go, the call waits its turn
    await waitFor(() => expect(app.submit).toHaveBeenCalled());
    expect(app.submit.mock.calls[0][0]).toEqual(["/music/interview.m4a"]);
    expect(app.transcribeEntry).not.toHaveBeenCalled();
    expect(app.setPendingFiles).toHaveBeenCalledWith(null);
    expect(app.setPendingCall).not.toHaveBeenCalled();
  });
});
