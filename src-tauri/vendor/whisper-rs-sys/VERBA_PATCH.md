# Local patch to whisper-rs-sys 0.15.0

Copied unchanged from crates.io except for `whisper.cpp/src/whisper.cpp`,
function `median_filter`: when DTW timestamps are on and a segment spans fewer
audio frames than the median filter width (7 frames, about 0.14 s),
`WHISPER_ASSERT(filter_width < a->ne[2])` aborted the process. The patch copies
the input through unfiltered instead.

Drop this vendored copy once an upstream whisper-rs-sys release contains a fix.
