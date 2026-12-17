# Local patches to whisper-rs-sys 0.15.0

Copied unchanged from crates.io except for two changes in
`whisper.cpp/src/whisper.cpp` and one in `build.rs`.

## `build.rs` rebuilds when the vendored sources change

Upstream watches only `wrapper.h` and copies `whisper.cpp` into `OUT_DIR` once,
so an edit to the vendored C++ never reached the build without
`cargo clean -p whisper-rs-sys`. The build script now also watches
`whisper.cpp/{src,include,ggml,CMakeLists.txt}` and refreshes the copy on every
run.

## `median_filter`

When DTW timestamps are on and a segment spans fewer audio frames than the
median filter width (7 frames, about 0.14 s),
`WHISPER_ASSERT(filter_width < a->ne[2])` aborted the process. The patch copies
the input through unfiltered instead.

## `carry_initial_prompt` defaults to true

In `whisper_full_default_params`. Scribello passes the glossary as the initial
prompt of each ~60 s chunk, which whisper.cpp decodes in two 30 s windows.
Without the carry, the second window is conditioned on the last 224 tokens of
"glossary + text of the first window", so the glossary's first terms (the most
important ones) fall out. whisper-rs 0.16 has no setter for the field, so the
default is changed here.

Drop this vendored copy once upstream whisper-rs-sys fixes `median_filter` and
whisper-rs exposes `carry_initial_prompt`.
