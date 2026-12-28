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
