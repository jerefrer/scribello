# Windows call recording: test list

Scribello can record a call (the sound of the other side plus, optionally, your
own microphone), show live captions over the meeting, and transcribe the
recording afterwards. This feature has been built and tested on a Mac only.
This list is how we find out whether it works on a real Windows PC.

No programming knowledge is needed. Follow the steps in order and, for each
one, note whether the result matched the "Expected" line.

## What to install

- The Scribello Windows installer (`Scribello-Windows-setup.exe`) from the
  draft release that was shared with you. Not the public release: only the
  draft contains call recording.
- Zoom (free account is fine), to hold a test meeting alone.
- Headphones with a microphone, or a headset, plus the PC's own speakers to
  compare with.

## What to report back

For every step: "OK", or "Not OK" with a sentence on what you saw instead, and a
screenshot if the screen looks wrong. Also send:

- The log file (see below), after the whole list, or right after any crash.
- The `call.wav` of the entry from step 8 (see below), if it does not play.
- Windows version (Settings > System > About) and the names of your speakers
  and headphones.

## Where things are on Windows

Scribello's identifier is `me.frerejeremy.scribello`.

- Data folder (paste in the File Explorer address bar):
  `%APPDATA%\me.frerejeremy.scribello`
- Each recording or transcript is a sub-folder of
  `%APPDATA%\me.frerejeremy.scribello\transcripts\`, named with a long random id.
  A call entry holds `call.wav` (the recording), `meta.json`, and after
  transcription `result.json`. The most recently modified folder is the latest.
- Log folder:
  `%LOCALAPPDATA%\me.frerejeremy.scribello\logs`
  (file `Scribello.log`; only the current run and the previous one are kept, so
  copy it soon after a problem).

## Baseline (pending)

Before judging the call list, we need to know that plain file transcription
works on this PC with the current public release, otherwise a failure below
could have nothing to do with calls.

Status: **pending, not run yet.**

To do first: install the current public release of Scribello, transcribe a
5-minute audio file, and note the outcome (finished or failed, how long it
took, any error message). If this fails, stop and report: it is a separate
problem to fix before the call list means anything. Then install the draft
build for the list below.

Result: _to be filled in by the tester._

## The list

Use a Zoom test meeting you start alone (Zoom > New meeting). Play something
with speech in it so there is sound from "the other side", for example a
YouTube video of a French talk in a browser, or the Zoom test speaker button.

1. **Install.** Run the installer, open Scribello.
   Expected: the app opens with no error, and the main window shows the usual
   transcription screen.

2. **"Record a call" is available.** Look for the Record a call button on the
   main window.
   Expected: the button is there and clickable. It is not greyed out and there
   is no message saying calls are unsupported.

3. **Start a call recording.** Start a Zoom test meeting. Plug in your
   headphones. In Scribello, choose Record a call with live captions on,
   French as the language, and the microphone on (pick the headset
   microphone). Start. If the captions model is not installed, let it download
   first.
   Expected: a new entry appears marked as recording with a running timer, and
   Windows does not show an error.

4. **Captions over Zoom.** Play French speech (video or talk to the headset
   while a second device plays, as you prefer). Do it once with the Zoom window
   maximised, then once with Zoom in full-screen mode (the full-screen button
   in Zoom).
   Expected: captions appear over Zoom within about 3 seconds of someone
   speaking, in both cases, and stay on top of the meeting. Note which of the
   two cases (maximised or full-screen) does not show them, if any.

5. **Caption shape and position.** Switch the captions to the panel shape, drag
   the captions window to another place, then stop the call and start a new one.
   Expected: the panel keeps its shape, and the new call opens the captions at
   the place you moved them to.

6. **Unplug the headphones mid-call.** During a recording, pull the headphones
   out of the PC.
   Expected: the app does not crash and the recording entry stays visible. Either
   an error is shown or the recording continues. Say which. (The sound of the
   other side may stop being captured after the unplug; that is acceptable for
   now, but tell us.) Then press Stop.
   Expected: the entry ends up as a recorded call that can be opened.

7. **Stop, then transcribe in full.** Make a new short call recording (about
   2 minutes of speech), press Stop, then press the button to transcribe the
   recording completely.
   Expected: the transcription finishes with no error, the transcript shows
   the speech, and pressing play plays the recording in sync with the text.
   Also compare: the entry's duration should be close to the real time the call
   lasted (within a few seconds). Tell us the real duration and the one shown.
   This recording has the microphone on: when you play it, report any echo
   (the other side heard twice) and whether your voice and the other side's
   are out of step, and by roughly how much.

8. **Kill the app mid-call.** Start another recording, speak or play sound for
   about 30 seconds, then open Task Manager (Ctrl+Shift+Esc), find Scribello,
   and click End task.
   Expected: no crash dialog from Windows other than the app closing. Open the
   entry folder (see "Where things are") and play `call.wav` in any player: it
   plays up to roughly the moment you killed the app (the last 2 seconds may
   be missing). Then reopen Scribello: the entry is listed as a recorded call,
   not stuck on "recording".

9. **Delete a call entry.** In the list, delete one call entry.
   Expected: before deleting, the app warns you and the warning mentions the
   audio (the recording is deleted with the entry). After confirming, the
   entry and its folder are gone, and no "file in use" error appears.

10. **Quit during a call.** Start a recording and close the main window (the X)
    without stopping first.
    Expected: Scribello asks whether to stop the call before quitting; it does
    not close silently. Confirm: the call is stopped and the entry is a normal
    recorded call with the sound up to the quit.

11. **Silence, microphone off.** Make sure nothing plays any sound (pause
    videos, mute Zoom). Start a recording with the microphone off and live
    captions off, wait 30 seconds with nothing playing, then press Stop.
    Expected: while recording, a small floating window shows a red dot, the
    timer and Stop. After the stop, the entry's duration should be about the
    timer's duration (about 30 seconds). Report what you see: the duration
    shown, and whether `call.wav` plays for that long. Windows may deliver no
    sound at all when nothing plays, and the recording could then come out
    shorter: that is exactly what this step checks.

## After the list

Send the report, the log file and, if anything went wrong, the sound file of the
entry concerned. If a step failed, we fix it and ask you to re-run only the
failed steps, plus step 7.
