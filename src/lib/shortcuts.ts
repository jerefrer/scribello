// Display helpers for keyboard shortcuts (Tauri accelerators and in-app keys).

export const IS_MAC = typeof navigator !== "undefined" && navigator.platform.includes("Mac");

const KEY_GLYPHS: Record<string, string> = { Left: "←", Right: "→", Up: "↑", Down: "↓" };

/** Split a Tauri accelerator into display labels for this platform. */
export function prettyAccelerator(acc: string): string[] {
  return acc
    .split("+")
    .filter(Boolean)
    .map((part) => {
      if (KEY_GLYPHS[part]) return KEY_GLYPHS[part];
      switch (part) {
        case "Control":
        case "Ctrl":
          return IS_MAC ? "⌃" : "Ctrl";
        case "Alt":
        case "Option":
          return IS_MAC ? "⌥" : "Alt";
        case "Shift":
          return IS_MAC ? "⇧" : "Shift";
        case "Command":
        case "Cmd":
        case "Super":
          return IS_MAC ? "⌘" : "Win";
        case "CommandOrControl":
        case "CmdOrCtrl":
          return IS_MAC ? "⌘" : "Ctrl";
        default:
          return part;
      }
    });
}

/** An accelerator as one compact string, for tooltips: "⌃⌥Space" on macOS, "Ctrl+Alt+Space" elsewhere. */
export function acceleratorLabel(acc: string): string {
  return prettyAccelerator(acc).join(IS_MAC ? "" : "+");
}

/** The platform's command key: ⌘ on macOS, Ctrl elsewhere. */
export const MOD = IS_MAC ? "⌘" : "Ctrl+";
