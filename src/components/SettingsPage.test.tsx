// @vitest-environment happy-dom

import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import type { AppInfo, CallSettings, TranslationTarget } from "../lib/api";
import { I18nProvider } from "../lib/i18n";

const backend = vi.hoisted(() => ({
  targets: [] as TranslationTarget[],
  saveCallSettings: vi.fn(async (_patch: Partial<CallSettings>) => {}),
  deleteTranslation: vi.fn(async (_code: string) => {}),
  info: null as AppInfo | null,
}));

vi.mock("../lib/api", () => ({
  api: {
    callMicrophones: async () => [],
    translationTargets: async () => backend.targets,
    deleteTranslation: backend.deleteTranslation,
  },
}));
vi.mock("../lib/updater", () => ({
  useUpdater: () => ({ version: "1.0.0", status: { kind: "idle" }, checkNow: () => {}, restart: () => {} }),
}));
vi.mock("../state", () => ({
  useApp: () => ({ info: backend.info, saveSettings: async () => {}, saveCallSettings: backend.saveCallSettings, download: null, startDownload: async () => true }),
}));

import { SettingsPage } from "./SettingsPage";

function info(calls: Partial<CallSettings> = {}): AppInfo {
  return {
    installed: { accurate: true, fast: true, speakers: true },
    locale: "en",
    settings: {
      quality: "accurate",
      languages: [],
      speakers: null,
      skipSeconds: 5,
      shortcutPlayPause: "Control+Alt+Space",
      shortcutBack: "Control+Alt+Left",
      shortcutForward: "Control+Alt+Right",
      clickToSeek: true,
      uiLanguage: null,
      autoUpdate: true,
      calls: { recordMic: true, micId: null, captions: true, translateTo: null, shape: "bar", textSize: 20, showTranslation: true, window: null, ...calls },
    },
  };
}

function renderPage() {
  render(
    <I18nProvider lang="en">
      <SettingsPage />
    </I18nProvider>,
  );
}

afterEach(() => {
  cleanup();
  backend.targets = [];
  backend.saveCallSettings.mockClear();
  backend.deleteTranslation.mockClear();
});

describe("SettingsPage calls section", () => {
  it("should save the captions shape through the call settings when it changes", () => {
    // Arrange
    backend.info = info({ shape: "bar" });
    renderPage();

    // Act
    fireEvent.click(screen.getByRole("button", { name: "Panel" }));

    // Assert
    expect(backend.saveCallSettings).toHaveBeenCalledWith({ shape: "panel" });
  });

  it("should list a downloaded translation model with its size and delete it on request", async () => {
    // Arrange
    backend.info = info();
    backend.targets = [
      { code: "fr", name: "French", installed: true, size: 156_000_000 },
      { code: "es", name: "Spanish", installed: false, size: 163_000_000 },
    ];
    renderPage();

    // Act
    const del = await screen.findByRole("button", { name: "Delete French" });

    // Assert
    expect(screen.getByText(/156/)).toBeTruthy();
    expect(screen.queryByRole("button", { name: "Delete Spanish" })).toBeNull();
    fireEvent.click(del);
    await waitFor(() => expect(backend.deleteTranslation).toHaveBeenCalledWith("fr"));
  });
});
