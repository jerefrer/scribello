# Sound tagging model

`model.int8.onnx` tells speech from music, singing and chanting, so Scribello
can leave passages without speech untranscribed instead of letting Whisper
invent text over them.

- Model: Zipformer (small) audio tagging, trained on AudioSet by the k2-fsa
  project, int8 ONNX export for sherpa-onnx.
- Source: https://huggingface.co/k2-fsa/sherpa-onnx-zipformer-small-audio-tagging-2024-04-15
  (training recipe: https://github.com/k2-fsa/icefall/pull/1421)
- Licence: Apache 2.0.

`class_labels_indices.csv`: the AudioSet ontology's 527 class names, shipped
with the model. AudioSet is published by Google under CC BY 4.0.
