// @vitest-environment happy-dom

import { act, cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import type { Meta } from "../lib/api";
import { I18nProvider } from "../lib/i18n";

const recording: Meta = {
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
  order: [] as string[],
  stopSucceeds: true,
  quitRequested: null as (() => void) | null,
}));

vi.mock("@tauri-apps/plugin-process", () => ({
  exit: vi.fn(async () => {
    backend.order.push("exit");
  }),
}));
vi.mock("../lib/api", () => ({
  events: {
    onQuitRequested: async (cb: () => void) => {
      backend.quitRequested = cb;
      return () => {};
    },
    onCallTick: async () => () => {},
  },
}));
vi.mock("../state", () => ({
  useApp: () => ({
    recording,
    stopCall: async () => {
      backend.order.push("stop");
      return backend.stopSucceeds;
    },
  }),
}));

import { QuitGuard } from "./CallRecording";

async function askToQuit() {
  render(
    <I18nProvider lang="en">
      <QuitGuard />
    </I18nProvider>,
  );
  await waitFor(() => expect(backend.quitRequested).not.toBeNull());
  act(() => backend.quitRequested?.());
  fireEvent.click(screen.getByRole("button", { name: "Stop and quit" }));
}

afterEach(() => {
  cleanup();
  backend.order = [];
  backend.stopSucceeds = true;
  backend.quitRequested = null;
});

describe("QuitGuard", () => {
  it("should stop the call before exiting when quitting is confirmed", async () => {
    // Arrange + Act
    await askToQuit();

    // Assert
    await waitFor(() => expect(backend.order).toEqual(["stop", "exit"]));
  });

  it("should keep the app open when the call could not be stopped", async () => {
    // Arrange
    backend.stopSucceeds = false;

    // Act
    await askToQuit();

    // Assert
    await waitFor(() => expect(screen.queryByRole("button", { name: "Stop and quit" })).toBeNull());
    expect(backend.order).toEqual(["stop"]);
  });
});
