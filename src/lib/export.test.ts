import { describe, expect, it } from "vitest";
import type { ExportDoc, ExportParagraph, ExportWord } from "./doc";
import { timestamp, toDocx, toSrt, toText } from "./export";

/** Build a paragraph from [text, start, end] triples (null times = untimed). */
function para(
  speaker: number,
  name: string,
  words: [string, number | null, number | null][],
): ExportParagraph {
  const ws: ExportWord[] = words.map(([text, start, end]) => ({ text, start, end }));
  return {
    speaker,
    speakerName: name,
    start: ws.find((w) => w.start !== null)?.start ?? null,
    text: ws.map((w) => w.text).join(" "),
    words: ws,
  };
}

function doc(...paragraphs: ExportParagraph[]): ExportDoc {
  return { title: "Talk", duration: null, paragraphs };
}

const BOTH = { timestamps: true, speakers: true };

describe("timestamp", () => {
  it("should format minutes and seconds when under one hour", () => {
    // Arrange / Act / Assert
    expect(timestamp(245)).toBe("4:05");
    expect(timestamp(0)).toBe("0:00");
  });

  it("should include hours without leading zero when over one hour", () => {
    expect(timestamp(3725)).toBe("1:02:05");
  });
});

describe("toText", () => {
  it("should print no speaker header when the document has one speaker", () => {
    // Arrange
    const d = doc(para(0, "Ann", [["Hello", 1, 2]]), para(0, "Ann", [["Again", 3, 4]]));
    // Act
    const out = toText(d, BOTH);
    // Assert
    expect(out).toBe("Talk\n\n[0:01] Hello\n\n[0:03] Again\n");
  });

  it("should print a header only on speaker change when two speakers alternate", () => {
    // Arrange
    const d = doc(
      para(0, "Ann", [["One", 0, 1]]),
      para(0, "Ann", [["Two", 5, 6]]),
      para(1, "Bob", [["Three", 65, 66]]),
    );
    // Act
    const out = toText(d, BOTH);
    // Assert
    expect(out).toBe("Talk\n\nAnn (0:00)\nOne\n\n[0:05] Two\n\nBob (1:05)\nThree\n");
  });

  it("should omit timestamps when the option is off", () => {
    const d = doc(para(0, "Ann", [["One", 0, 1]]), para(1, "Bob", [["Two", 5, 6]]));
    const out = toText(d, { timestamps: false, speakers: true });
    expect(out).toBe("Talk\n\nAnn\nOne\n\nBob\nTwo\n");
  });

  it("should omit headers when speakers is off", () => {
    const d = doc(para(0, "Ann", [["One", 0, 1]]), para(1, "Bob", [["Two", 5, 6]]));
    const out = toText(d, { timestamps: true, speakers: false });
    expect(out).toBe("Talk\n\n[0:00] One\n\n[0:05] Two\n");
  });

  it("should print the bare text when the paragraph start is null", () => {
    const d = doc(para(0, "Ann", [["typed", null, null]]), para(1, "Bob", [["Two", 5, 6]]));
    const out = toText(d, BOTH);
    expect(out).toBe("Talk\n\nAnn\ntyped\n\nBob (0:05)\nTwo\n");
  });

  it("should return only the title when the document is empty", () => {
    expect(toText(doc(), BOTH)).toBe("Talk\n");
  });
});

describe("toSrt", () => {
  it("should return an empty string when there are no cues", () => {
    expect(toSrt(doc())).toBe("");
  });

  it("should split the cue when the gap exceeds 0.8 seconds", () => {
    // Arrange
    const d = doc(para(0, "A", [["Hello", 0, 0.5], ["there", 0.6, 1], ["friend", 2, 2.5]]));
    // Act
    const out = toSrt(d);
    // Assert
    expect(out).toBe(
      "1\n00:00:00,000 --> 00:00:01,000\nHello there\n\n2\n00:00:02,000 --> 00:00:02,500\nfriend\n\n",
    );
  });

  it("should split the cue when it would last more than 6 seconds", () => {
    const d = doc(para(0, "A", [["a", 0, 1], ["b", 1.5, 3], ["c", 3.5, 5], ["d", 5.5, 6.5]]));
    const out = toSrt(d);
    expect(out).toContain("1\n00:00:00,000 --> 00:00:05,000\na b c\n");
    expect(out).toContain("2\n00:00:05,500 --> 00:00:06,500\nd\n");
  });

  it("should start a new cue when the speaker changes", () => {
    const d = doc(para(0, "A", [["Hi", 0, 0.3]]), para(1, "B", [["Yo", 0.4, 0.8]]));
    const out = toSrt(d);
    expect(out).toContain("1\n00:00:00,000 --> 00:00:00,390\nHi\n");
    expect(out).toContain("2\n00:00:00,400 --> 00:00:00,900\nYo\n");
  });

  it("should break after a sentence end when the cue has at least 30 characters", () => {
    const d = doc(
      para(0, "A", [
        ["This", 0, 0.2], ["is", 0.2, 0.4], ["a", 0.4, 0.5], ["fairly", 0.5, 0.8], ["long", 0.8, 1],
        ["sentence.", 1, 1.4], ["Next", 1.5, 1.8],
      ]),
    );
    const out = toSrt(d);
    expect(out).toContain("This is a fairly long sentence.\n");
    expect(out).toContain("2\n00:00:01,500");
  });

  it("should wrap text on two lines at the space nearest the middle when over 42 characters", () => {
    // 10 words of 5 chars = 59 chars joined
    const words: [string, number, number][] = Array.from({ length: 10 }, (_, i) => [
      "abcde",
      i * 0.3,
      i * 0.3 + 0.25,
    ]);
    const out = toSrt(doc(para(0, "A", words)));
    expect(out).toContain("abcde abcde abcde abcde abcde\nabcde abcde abcde abcde abcde\n");
  });

  it("should attach an untimed word to the current cue", () => {
    const d = doc(para(0, "A", [["Hello", 0, 0.5], ["typed", null, null], ["world", 0.6, 1]]));
    const out = toSrt(d);
    expect(out).toBe("1\n00:00:00,000 --> 00:00:01,000\nHello typed world\n\n");
  });

  it("should fold a cue with no timed word into the previous cue", () => {
    const d = doc(para(0, "A", [["Hello", 0, 0.5]]), para(1, "B", [["typed", null, null]]));
    expect(toSrt(d)).toBe("1\n00:00:00,000 --> 00:00:00,500\nHello typed\n\n");
  });

  it("should clamp the end before the next cue start when the minimum duration would overlap", () => {
    // First cue lasts 0.1 s (min 0.5 s would reach 0.5), next cue starts at 0.3 s after a speaker change.
    const d = doc(para(0, "A", [["Hi", 0, 0.1]]), para(1, "B", [["Yo", 0.3, 1]]));
    const out = toSrt(d);
    expect(out).toContain("1\n00:00:00,000 --> 00:00:00,290\nHi\n");
  });

  it("should format hours and milliseconds when times are large", () => {
    const d = doc(para(0, "A", [["Late", 3725.123, 3726.456]]));
    expect(toSrt(d)).toBe("1\n01:02:05,123 --> 01:02:06,456\nLate\n\n");
  });
});

describe("toDocx", () => {
  it("should return a non-empty ZIP archive when exporting a document", async () => {
    // Arrange
    const d = doc(para(0, "Ann", [["One", 0, 1]]), para(1, "Bob", [["Two", 5, 6]]));
    // Act
    const bytes = await toDocx(d, BOTH);
    // Assert
    expect(bytes).toBeInstanceOf(Uint8Array);
    expect(bytes.length).toBeGreaterThan(0);
    expect(String.fromCharCode(bytes[0], bytes[1])).toBe("PK");
  });

  it("should return a valid archive when the document is empty", async () => {
    const bytes = await toDocx(doc(), BOTH);
    expect(String.fromCharCode(bytes[0], bytes[1])).toBe("PK");
  });
});
