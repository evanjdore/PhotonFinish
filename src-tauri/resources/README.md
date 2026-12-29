# Bundled files

`sketch.safetensors` — weights for the Sketch style's drawing network.

- From: "Learning to generate line drawings that convey geometry and semantics",
  Caroline Chan, Frédo Durand and Phillip Isola, CVPR 2022.
- Code: <https://github.com/carolineec/informative-drawings> (MIT licence).
- Weights: `model.pth` ("style 1") from the author's demo at
  <https://huggingface.co/spaces/carolineec/informativedrawings>, which is tagged
  `license: mit`. SHA-256 of the original file:
  `c686ced2a666b4850b4bb6ccf0748031c3eda9f822de73a34b8979970d90f0c6`.
- Converted with `tools/convert_sketch_weights.py`; the numbers are unchanged.

The author has not answered a public question asking her to confirm the licence of
the weights themselves (issue 25 on the GitHub repository). If that matters for how
you share Photon Finish, delete `sketch.safetensors`: the app still builds and runs,
and simply does not offer the Sketch style.

`u2net.onnx` — the network that finds a picture's subject, for "Remove the background".

- From: "U²-Net: Going Deeper with Nested U-Structure for Salient Object Detection",
  Xuebin Qin and others, Pattern Recognition 2020.
- Code and weights: <https://github.com/xuebinqin/U-2-Net> (Apache-2.0 licence).
- This file is the ONNX conversion published with the rembg project:
  <https://github.com/danielgatis/rembg/releases/download/v0.0.0/u2net.onnx>.
  SHA-256: `8d10d2f3bb75ae3b6d527c77944fc5e7dcd94b29809d47a739a7a728a912b491`.
- At 176 MB it is too large to keep in the GitHub repository, so it is not checked in.
  Run `scripts/fetch-models.sh` once after cloning to download it; the release build
  does this itself. Without the file the app still builds and runs, and simply does not
  offer to remove backgrounds.
