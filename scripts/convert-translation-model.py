#!/usr/bin/env python3
"""Convert a Helsinki-NLP Opus-MT model into the files Scribello's translator loads.

Input: a local download of a Hugging Face `Helsinki-NLP/opus-mt-en-XX` repo
(`pytorch_model.bin`, `config.json`, `source.spm`, `target.spm`, `vocab.json`).

Output directory, read by `engine::translate::Translator::load`:
  model.safetensors      weights in float16 (loaded as float32 by the app); the
                         tied/duplicated embeddings and the sinusoidal position
                         tables, which candle recomputes, are left out
  config.json            only the fields candle's `marian::Config` reads, plus
                         `source_prefix` when the model needs a target token
  tokenizer-source.json  Hugging Face `tokenizers` file built from source.spm
  tokenizer-target.json  the same from target.spm (decodes the output ids)

The tokenizer build mirrors candle's `marian-mt` example (`spm.rs`) and the
`transformers` SpmConverter: a Unigram model indexed by vocab.json ids, the spm
precompiled normalizer, and a Metaspace pre-tokenizer and decoder.

Multi-target models (`opus-mt-en-ROMANCE`, `opus-mt-en-zh`) pick the output
language from a sentence-initial token such as `>>pt<<`. `--prefix` names it:
the token becomes a special token of the source tokenizer (so it stays one id)
and `source_prefix` in config.json tells the app to put it before each text.

Usage (in a venv with torch, safetensors, sentencepiece, protobuf, tokenizers):
  python3 -I scripts/convert-translation-model.py <hf-download-dir> <out-dir> [--prefix '>>pt<<']

`torch.load(..., weights_only=True)` refuses pickled code, so a tampered
checkpoint cannot run anything here.
"""

import argparse
import json
import sys
from pathlib import Path

import torch
from safetensors.torch import save_file
from sentencepiece import sentencepiece_model_pb2
from tokenizers import AddedToken, Regex, Tokenizer, decoders, models, normalizers, pre_tokenizers

SPECIAL_TOKENS = ["</s>", "<unk>", "<pad>"]
UNUSED_PIECE = ("<NIL>", -100.0)

CONFIG_FIELDS = [
    "vocab_size",
    "decoder_vocab_size",
    "max_position_embeddings",
    "encoder_layers",
    "encoder_ffn_dim",
    "encoder_attention_heads",
    "decoder_layers",
    "decoder_ffn_dim",
    "decoder_attention_heads",
    "use_cache",
    "is_encoder_decoder",
    "activation_function",
    "d_model",
    "decoder_start_token_id",
    "scale_embedding",
    "pad_token_id",
    "eos_token_id",
    "forced_eos_token_id",
    "share_encoder_decoder_embeddings",
]

# Recomputed by candle (sinusoidal positions) or tied to `model.shared.weight`.
DROPPED_WEIGHTS = {
    "lm_head.weight",
    "model.encoder.embed_tokens.weight",
    "model.decoder.embed_tokens.weight",
    "model.encoder.embed_positions.weight",
    "model.decoder.embed_positions.weight",
}


def convert_weights(src: Path, out: Path) -> None:
    state = torch.load(src / "pytorch_model.bin", weights_only=True, map_location="cpu")
    tensors = {
        name: tensor.to(torch.float16).contiguous()
        for name, tensor in state.items()
        if name not in DROPPED_WEIGHTS
    }
    save_file(tensors, str(out / "model.safetensors"))


def convert_config(src: Path, out: Path, prefix: str | None) -> None:
    hf = json.loads((src / "config.json").read_text())
    config = {}
    for field in CONFIG_FIELDS:
        if field in hf:
            config[field] = hf[field]
        elif field == "decoder_vocab_size":
            config[field] = hf["vocab_size"]
        elif field == "share_encoder_decoder_embeddings":
            config[field] = True
        else:
            sys.exit(f"config.json has no {field}")
    if prefix is not None:
        config["source_prefix"] = prefix
    (out / "config.json").write_text(json.dumps(config, indent=2) + "\n")


def build_tokenizer(spm_file: Path, vocab: dict[str, int], extra: list[str]) -> Tokenizer:
    proto = sentencepiece_model_pb2.ModelProto()
    proto.ParseFromString(spm_file.read_bytes())

    pieces = [UNUSED_PIECE] * (max(vocab.values()) + 1)
    for piece in proto.pieces:
        index = vocab.get(piece.piece)
        if index is not None:
            pieces[index] = (piece.piece, piece.score)
    special = [(token, vocab[token]) for token in SPECIAL_TOKENS + extra if token in vocab]
    for token, index in special:
        if pieces[index] == UNUSED_PIECE:
            pieces[index] = (token, 0.0)

    tokenizer = Tokenizer(
        models.Unigram(pieces, vocab["<unk>"], proto.trainer_spec.byte_fallback)
    )
    tokenizer.normalizer = normalizers.Sequence(
        [
            normalizers.Precompiled(proto.normalizer_spec.precompiled_charsmap),
            normalizers.Replace(Regex(" {2,}"), " "),
        ]
    )
    tokenizer.pre_tokenizer = pre_tokenizers.Metaspace(replacement="▁", prepend_scheme="always")
    tokenizer.decoder = decoders.Metaspace(replacement="▁", prepend_scheme="always")
    tokenizer.add_special_tokens([AddedToken(token, special=True) for token, _ in special])
    return tokenizer


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("src", type=Path, help="local download of the Hugging Face repo")
    parser.add_argument("out", type=Path, help="directory to write the converted files to")
    parser.add_argument("--prefix", help="target-language token of a multi-target model, e.g. '>>pt<<'")
    args = parser.parse_args()
    vocab = json.loads((args.src / "vocab.json").read_text())
    if args.prefix is not None and args.prefix not in vocab:
        sys.exit(f"{args.prefix} is not in the model's vocabulary")
    args.out.mkdir(parents=True, exist_ok=True)
    convert_weights(args.src, args.out)
    convert_config(args.src, args.out, args.prefix)
    extra = [args.prefix] if args.prefix is not None else []
    build_tokenizer(args.src / "source.spm", vocab, extra).save(str(args.out / "tokenizer-source.json"))
    build_tokenizer(args.src / "target.spm", vocab, []).save(str(args.out / "tokenizer-target.json"))


if __name__ == "__main__":
    main()
