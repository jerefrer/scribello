// Small on/off preferences of this window (such as showing the video), kept
// in the webview's storage. Storage can be unavailable; the flag is then off.

const PREFIX = "scribello.";

export function readFlag(name: string, storage?: Storage): boolean {
  try {
    return (storage ?? localStorage).getItem(PREFIX + name) === "1";
  } catch {
    return false;
  }
}

export function writeFlag(name: string, on: boolean, storage?: Storage) {
  try {
    (storage ?? localStorage).setItem(PREFIX + name, on ? "1" : "0");
  } catch {
    // Not remembered this time; the choice still applies until the window closes.
  }
}
