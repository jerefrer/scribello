// @vitest-environment happy-dom

import { act, renderHook, waitFor } from "@testing-library/react";
import type { ReactNode } from "react";
import { afterEach, describe, expect, it, vi } from "vitest";
import type { AppInfo, CallOptions, Meta } from "./lib/api";

const call: Meta = {
  id: "call-1",
  title: "Call",
  audioPath: "/library/call-1/call.wav",
  createdAt: 0,
  status: "recording",
  options: { languages: [], speakers: null, quality: "accurate", useGlossary: true },
  speakerNames: [],
  source: "call",
};

const backend = vi.hoisted(() => ({
  info: null as AppInfo | null,
  onJobStatus: null as ((m: Meta) => void) | null,
  stopError: null as string | null,
  subscribed: async () => () => {},
}));

vi.mock("./lib/api", () => ({
  api: {
    appInfo: async () => backend.info,
    listTranscripts: async () => [],
    callSupport: async () => ({ kind: "ready" }),
    startCall: async (_options: CallOptions) => call,
    stopCall: async () => {
      if (backend.stopError) throw backend.stopError;
      return { ...call, status: "done" };
    },
  },
  events: {
    onJobStatus: async (cb: (m: Meta) => void) => {
      backend.onJobStatus = cb;
      return () => {};
    },
    onJob: backend.subscribed,
    onDownload: backend.subscribed,
    onCallSettings: backend.subscribed,
  },
}));

import { AppProvider, useApp } from "./state";

function appInfo(): AppInfo {
  return {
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
}

const OPTIONS: CallOptions = { recordMic: true, micId: null, captions: true, language: null, translateTo: null };
const wrapper = ({ children }: { children: ReactNode }) => <AppProvider>{children}</AppProvider>;

async function recordingCall() {
  backend.info = appInfo();
  const hook = renderHook(() => useApp(), { wrapper });
  await waitFor(() => expect(hook.result.current.info).not.toBeNull());
  await act(() => hook.result.current.startCall(OPTIONS, ["fr", "en"]));
  return hook;
}

afterEach(() => {
  backend.onJobStatus = null;
  backend.stopError = null;
});

describe("AppProvider calls", () => {
  it("should offer the full transcription with the hint and the sheet's languages when the call ends", async () => {
    // Arrange
    const { result } = await recordingCall();
    expect(result.current.recording?.id).toBe("call-1");

    // Act: the call ends, from either window
    act(() => backend.onJobStatus?.({ ...call, status: "done", duration: 612.4 }));

    // Assert
    expect(result.current.pendingCall).toEqual({
      entry: { ...call, status: "done", duration: 612.4 },
      languages: ["fr", "en"],
      hint: true,
    });
    expect(result.current.recording).toBeNull();
  });

  it("should report a failed stop and say so to the caller", async () => {
    // Arrange
    const { result } = await recordingCall();
    backend.stopError = "the recording thread panicked";

    // Act
    let stopped = true;
    await act(async () => {
      stopped = await result.current.stopCall();
    });

    // Assert
    expect(stopped).toBe(false);
    expect(result.current.callFailure).toEqual({ message: "the recording thread panicked" });
  });
});
