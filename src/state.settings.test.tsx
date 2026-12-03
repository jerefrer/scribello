// @vitest-environment happy-dom

import { act, renderHook, waitFor } from "@testing-library/react";
import type { ReactNode } from "react";
import { describe, expect, it, vi } from "vitest";
import type { AppInfo, CallSettings, Settings } from "./lib/api";

const backend = vi.hoisted(() => ({
  info: null as AppInfo | null,
  onCallSettings: null as ((calls: CallSettings) => void) | null,
  setSettings: vi.fn(async (_settings: Settings) => undefined),
  subscribed: async () => () => {},
}));

vi.mock("./lib/api", () => ({
  api: {
    appInfo: async () => backend.info,
    listTranscripts: async () => [],
    callSupport: async () => ({ kind: "ready" }),
    setSettings: backend.setSettings,
  },
  events: {
    onJobStatus: backend.subscribed,
    onJob: backend.subscribed,
    onDownload: backend.subscribed,
    onCallTick: backend.subscribed,
    onCallSettings: async (cb: (calls: CallSettings) => void) => {
      backend.onCallSettings = cb;
      return () => {};
    },
  },
}));

import { AppProvider, useApp } from "./state";

function calls(patch: Partial<CallSettings> = {}): CallSettings {
  return {
    recordMic: true,
    micId: null,
    captions: true,
    translateTo: "fr",
    shape: "bar",
    textSize: 20,
    showTranslation: true,
    window: null,
    ...patch,
  };
}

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
      calls: calls(),
    },
  };
}

const wrapper = ({ children }: { children: ReactNode }) => <AppProvider>{children}</AppProvider>;

describe("AppProvider settings", () => {
  it("should keep the call settings the captions window changed when the main window saves a stale copy", async () => {
    // Arrange: the main window read the settings, then the captions window made the text larger
    backend.info = appInfo();
    const { result } = renderHook(() => useApp(), { wrapper });
    await waitFor(() => expect(result.current.info).not.toBeNull());
    const stale = result.current.info?.settings ?? appInfo().settings;
    act(() => backend.onCallSettings?.(calls({ textSize: 28 })));

    // Act
    await act(() => result.current.saveSettings({ ...stale, skipSeconds: 10 }));

    // Assert
    expect(result.current.info?.settings.calls.textSize).toBe(28);
    expect(result.current.info?.settings.skipSeconds).toBe(10);
  });
});
