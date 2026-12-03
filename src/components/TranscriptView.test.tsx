// @vitest-environment happy-dom

import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import type { Meta, Transcript } from "../lib/api";
import { I18nProvider } from "../lib/i18n";

const meta: Meta = {
  id: "call-1",
  title: "Call of Tuesday",
  audioPath: "/library/call-1/call.wav",
  createdAt: 0,
  status: "done",
  options: { languages: [], speakers: null, quality: "accurate", useGlossary: false },
  duration: 600,
  speakerNames: [],
  source: "call",
};

const draft: Transcript = {
  language: "en",
  duration: 600,
  speakers: 1,
  paragraphs: [{ speaker: 0, start: 0, words: [{ text: "Hello", start: 0, end: 1, prob: 1 }, { text: "everyone", start: 1, end: 2, prob: 1 }] }],
};

const backend = vi.hoisted(() => ({
  setPendingCall: vi.fn(),
  saveDoc: vi.fn(async () => {}),
  retryTranscription: vi.fn(async (id: string) => ({ id })),
  /** Entries the app knows; the recorded call when null. */
  transcripts: null as Meta[] | null,
}));

vi.mock("../lib/api", () => ({
  AUDIO_EXTENSIONS: [],
  api: {
    getTranscript: async () => ({ meta, result: null, doc: null, audioExists: false }),
    getDraft: async () => draft,
    saveDoc: backend.saveDoc,
    retryTranscription: backend.retryTranscription,
  },
}));
vi.mock("../state", () => ({
  useApp: () => ({
    transcripts: backend.transcripts ?? [meta],
    live: {},
    info: null,
    setPendingCall: backend.setPendingCall,
    updateMeta: () => {},
    removeTranscript: () => {},
  }),
}));

import { TranscriptView } from "./TranscriptView";

afterEach(() => {
  cleanup();
  backend.setPendingCall.mockClear();
  backend.saveDoc.mockClear();
  backend.retryTranscription.mockClear();
  backend.transcripts = null;
});

describe("TranscriptView of a recorded call", () => {
  it("should show the draft read-only and offer the full transcription", async () => {
    // Arrange
    const { container } = render(
      <I18nProvider lang="en">
        <TranscriptView id="call-1" />
      </I18nProvider>,
    );

    // Act
    const action = await screen.findByRole("button", { name: "Transcribe in full" });

    // Assert
    expect(await screen.findByText("Hello everyone")).toBeTruthy();
    expect(screen.getByText("Live draft")).toBeTruthy();
    expect(container.querySelector("[contenteditable], input, textarea")).toBeNull();
    expect(backend.saveDoc).not.toHaveBeenCalled();
    fireEvent.click(action);
    expect(backend.setPendingCall).toHaveBeenCalledWith({ entry: meta, languages: [], hint: false });
  });

  it("should warn that deleting a call entry deletes its recording too", async () => {
    // Arrange
    render(
      <I18nProvider lang="en">
        <TranscriptView id="call-1" />
      </I18nProvider>,
    );
    await screen.findByText("Hello everyone");

    // Act
    fireEvent.click(screen.getByRole("button", { name: "Delete" }));

    // Assert
    expect(await screen.findByText("The recording itself will be deleted too.")).toBeTruthy();
  });
});

describe("TranscriptView of a failed entry", () => {
  function renderFailed(entry: Meta, lang: "en" | "fr" = "en") {
    backend.transcripts = [entry];
    render(
      <I18nProvider lang={lang}>
        <TranscriptView id={entry.id} />
      </I18nProvider>,
    );
  }

  it("should offer to transcribe the recording of a failed call", async () => {
    // Arrange
    renderFailed({ ...meta, status: "failed", error: "the recording thread panicked" });

    // Act
    fireEvent.click(screen.getByRole("button", { name: "Transcribe the recording" }));

    // Assert
    expect(screen.queryByRole("button", { name: "Start again" })).toBeNull();
    expect(backend.retryTranscription).toHaveBeenCalledWith("call-1");
  });

  it("should say it in French for a call", () => {
    renderFailed({ ...meta, status: "failed" }, "fr");
    expect(screen.getByRole("button", { name: "Transcrire l'enregistrement" })).toBeTruthy();
  });

  it("should still offer to start a failed file transcription again", () => {
    renderFailed({ ...meta, id: "file-1", source: "file", status: "failed" });
    expect(screen.getByRole("button", { name: "Start again" })).toBeTruthy();
  });
});
