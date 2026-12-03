// @vitest-environment happy-dom

import { act, cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { AppInfo, CallSettings, Caption, CaptionShape, CaptionTranslation } from "../lib/api";

const listeners = vi.hoisted(() => ({
  caption: null as ((c: Caption) => void) | null,
  translation: null as ((t: CaptionTranslation) => void) | null,
  tick: null as ((id: string, elapsed: number) => void) | null,
}));

const backend = vi.hoisted(() => ({
  info: null as AppInfo | null,
  stopCall: vi.fn(async () => undefined),
  saved: [] as Partial<CallSettings>[],
  placed: [] as CaptionShape[],
}));

vi.mock("../lib/api", () => ({
  api: {
    appInfo: async () => backend.info,
    stopCall: backend.stopCall,
  },
  events: {
    onCaption: async (cb: (c: Caption) => void) => {
      listeners.caption = cb;
      return () => {};
    },
    onCaptionTranslation: async (cb: (t: CaptionTranslation) => void) => {
      listeners.translation = cb;
      return () => {};
    },
    onCallTick: async (cb: (id: string, elapsed: number) => void) => {
      listeners.tick = cb;
      return () => {};
    },
  },
}));

vi.mock("./captionsHost", () => ({
  saveCallSettings: async (patch: Partial<CallSettings>) => {
    backend.saved.push(patch);
  },
  placeForShape: async (shape: CaptionShape) => {
    backend.placed.push(shape);
    return null;
  },
  watchWindowRect: async () => () => {},
}));

import { CaptionsApp, captionsMode } from "./CaptionsApp";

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

function appInfo(callSettings: CallSettings, uiLanguage: string | null = "en"): AppInfo {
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
      uiLanguage,
      autoUpdate: true,
      calls: callSettings,
    },
  };
}

function say(utterance: number, text: string, isFinal = true) {
  act(() => listeners.caption?.({ utterance, start: 0, end: 1, text, language: "en", isFinal }));
}

function translate(utterance: number, text: string) {
  act(() => listeners.translation?.({ utterance, text, target: "fr" }));
}

async function renderWith(settings: CallSettings, uiLanguage: string | null = "en") {
  backend.info = appInfo(settings, uiLanguage);
  render(<CaptionsApp />);
  await screen.findByRole("button", { name: uiLanguage === "fr" ? "Arrêter l'enregistrement de l'appel" : "Stop recording the call" });
}

beforeEach(() => {
  backend.saved = [];
  backend.placed = [];
  backend.stopCall.mockClear();
});

afterEach(cleanup);

describe("CaptionsApp", () => {
  it("should hide the translations when the target-language toggle is pressed", async () => {
    // Arrange
    await renderWith(calls());
    say(1, "Hello everyone.");
    translate(1, "Bonjour à tous.");
    expect(screen.getByText("Bonjour à tous.")).toBeTruthy();

    // Act
    fireEvent.click(screen.getByRole("button", { name: "Hide the translation (FR)" }));

    // Assert
    expect(screen.queryByText("Bonjour à tous.")).toBeNull();
    expect(screen.getByText("Hello everyone.")).toBeTruthy();
    expect(backend.saved).toContainEqual({ showTranslation: false });
  });

  it("should label the toggle with the upper-cased target code and speak French when the interface is French", async () => {
    // Arrange
    await renderWith(calls({ translateTo: "de", showTranslation: false }), "fr");
    say(1, "Hello everyone.");

    // Act
    act(() => listeners.translation?.({ utterance: 1, text: "Hallo zusammen.", target: "de" }));

    // Assert
    const toggle = screen.getByRole("button", { name: "Afficher la traduction (DE)" });
    expect(toggle.textContent).toBe("DE");
  });

  it("should not offer the translation toggle when the call is not translated", async () => {
    // Arrange: the settings ask for French, but no translation comes
    await renderWith(calls({ translateTo: "fr" }));

    // Act
    say(1, "Hello everyone.");

    // Assert
    expect(screen.queryByRole("button", { name: "Hide the translation (FR)" })).toBeNull();
  });

  it("should keep the text size at 36 px at most", async () => {
    // Arrange
    await renderWith(calls({ textSize: 34 }));
    say(1, "Hello.");
    const larger = screen.getByRole("button", { name: "Larger text" });

    // Act
    fireEvent.click(larger);
    fireEvent.click(larger);

    // Assert
    expect(screen.getByText("Hello.").style.fontSize).toBe("36px");
    expect(backend.saved.at(-1)).toEqual({ textSize: 36 });
  });

  it("should keep the text size at 14 px at least", async () => {
    // Arrange
    await renderWith(calls({ textSize: 16 }));
    say(1, "Hello.");
    const smaller = screen.getByRole("button", { name: "Smaller text" });

    // Act
    fireEvent.click(smaller);
    fireEvent.click(smaller);

    // Assert
    expect(screen.getByText("Hello.").style.fontSize).toBe("14px");
  });

  it("should show every line once switched from the bar to the panel", async () => {
    // Arrange
    await renderWith(calls());
    say(1, "One.");
    say(2, "Two.");
    say(3, "Thr", false);
    expect(screen.queryByText("One.")).toBeNull();

    // Act
    fireEvent.click(screen.getByRole("button", { name: "Show as a panel" }));

    // Assert
    expect(screen.getByText("One.")).toBeTruthy();
    expect(screen.getByRole("button", { name: "Show as a bar" })).toBeTruthy();
    await waitFor(() => expect(backend.placed).toEqual(["panel"]));
    expect(backend.saved).toContainEqual({ shape: "panel" });
  });

  it("should drop the partial line when its final comes back empty", async () => {
    // Arrange
    await renderWith(calls());
    say(1, "Hello.");
    say(2, "uhm", false);

    // Act
    say(2, "", true);

    // Assert
    expect(screen.queryByText("uhm")).toBeNull();
    expect(screen.getByText("Hello.")).toBeTruthy();
  });

  it("should show the elapsed time of the call", async () => {
    // Arrange
    await renderWith(calls());

    // Act
    act(() => listeners.tick?.("call-1", 75.4));

    // Assert
    expect(screen.getByText("1:15")).toBeTruthy();
  });

  it("should stop the call from the Stop button", async () => {
    // Arrange
    await renderWith(calls());

    // Act
    fireEvent.click(screen.getByRole("button", { name: "Stop recording the call" }));

    // Assert
    await waitFor(() => expect(backend.stopCall).toHaveBeenCalledTimes(1));
  });

  describe("as the recording indicator", () => {
    async function renderIndicator(uiLanguage: string | null = "en") {
      backend.info = appInfo(calls({ captions: false }), uiLanguage);
      render(<CaptionsApp mode="indicator" />);
      await screen.findByRole("button", { name: uiLanguage === "fr" ? "Arrêter l'enregistrement de l'appel" : "Stop recording the call" });
    }

    it("should show the elapsed time and a Stop button but no captions", async () => {
      // Arrange
      await renderIndicator();

      // Act
      act(() => listeners.tick?.("call-1", 75.4));
      say(1, "Hello everyone.");

      // Assert
      expect(screen.getByRole("timer", { name: "Recording: 1:15" })).toBeTruthy();
      expect(screen.getByRole("group", { name: "Scribello is recording this call" })).toBeTruthy();
      expect(screen.queryByText("Hello everyone.")).toBeNull();
      expect(screen.queryByText("Captions will appear here as soon as someone speaks.")).toBeNull();
      expect(screen.queryByRole("button", { name: "Larger text" })).toBeNull();
    });

    it("should stop the call from its Stop button", async () => {
      // Arrange
      await renderIndicator();

      // Act
      fireEvent.click(screen.getByRole("button", { name: "Stop recording the call" }));

      // Assert
      await waitFor(() => expect(backend.stopCall).toHaveBeenCalledTimes(1));
    });

    it("should speak French when the interface is French", async () => {
      // Arrange + Act
      await renderIndicator("fr");

      // Assert
      expect(screen.getByRole("group", { name: "Scribello enregistre cet appel" })).toBeTruthy();
    });
  });

  it("should read the indicator mode from the window's address", () => {
    expect(captionsMode("?mode=indicator")).toBe("indicator");
    expect(captionsMode("")).toBe("captions");
    expect(captionsMode("?mode=other")).toBe("captions");
  });
});
