"""Convert an informative-drawings generator checkpoint (.pth) to .safetensors.

    python3 tools/convert_sketch_weights.py model.pth src-tauri/resources/sketch.safetensors

A .pth file is a Python pickle, which can run code when opened. This script opens it
with `weights_only=True`, which refuses anything but plain tensors, and writes the
safetensors format: an 8-byte header length, a JSON index, then raw little-endian
float32 data. Photon Finish reads that file directly and never opens a pickle.

Needs only PyTorch.
"""

import json
import struct
import sys

import torch


def write_safetensors(tensors, path, metadata):
    index, offset, blobs = {"__metadata__": metadata}, 0, []
    for name, tensor in tensors.items():
        data = tensor.detach().to(torch.float32).contiguous().numpy().astype("<f4").tobytes()
        index[name] = {"dtype": "F32", "shape": list(tensor.shape), "data_offsets": [offset, offset + len(data)]}
        offset += len(data)
        blobs.append(data)
    header = json.dumps(index, separators=(",", ":")).encode()
    header += b" " * (-len(header) % 8)
    with open(path, "wb") as out:
        out.write(struct.pack("<Q", len(header)))
        out.write(header)
        for blob in blobs:
            out.write(blob)


def main():
    if len(sys.argv) != 3:
        sys.exit(__doc__)
    source, target = sys.argv[1:]
    state = torch.load(source, map_location="cpu", weights_only=True)
    tensors = {name: value for name, value in state.items() if name.endswith((".weight", ".bias"))}
    write_safetensors(
        tensors,
        target,
        {
            "source": "github.com/carolineec/informative-drawings (Chan, Durand & Isola, CVPR 2022)",
            "license": "MIT",
        },
    )
    print(f"wrote {len(tensors)} tensors to {target}")


if __name__ == "__main__":
    main()
