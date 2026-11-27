# SPDX-License-Identifier: GPL-3.0-or-later
"""Convert Real-ESRGAN's small general model to ONNX for Lishkara's Enhance.

The model is realesr-general-x4v3 from https://github.com/xinntao/Real-ESRGAN
(BSD-3-Clause, by Xintao Wang et al.): 1.2 M parameters, 4x upscaling, made
for real-world photos (it also removes noise and JPEG blocks). Its authors
publish PyTorch weights only, so this script defines the network
(SRVGGNetCompact, copied from the paper's code) and exports it.

    uv run --index https://download.pytorch.org/whl/cpu \\
        --with torch --with onnx scripts/convert-esrgan.py WEIGHTS.pth OUT.onnx

Input: float32 RGB, values 0–1, shape [1, 3, H, W]. Output: [1, 3, 4H, 4W].
"""

import sys

import torch
from torch import nn
from torch.nn import functional as F


class SRVGGNetCompact(nn.Module):
    def __init__(self, num_in_ch=3, num_out_ch=3, num_feat=64, num_conv=32, upscale=4):
        super().__init__()
        self.upscale = upscale
        self.body = nn.ModuleList()
        self.body.append(nn.Conv2d(num_in_ch, num_feat, 3, 1, 1))
        self.body.append(nn.PReLU(num_parameters=num_feat))
        for _ in range(num_conv):
            self.body.append(nn.Conv2d(num_feat, num_feat, 3, 1, 1))
            self.body.append(nn.PReLU(num_parameters=num_feat))
        self.body.append(nn.Conv2d(num_feat, num_out_ch * upscale * upscale, 3, 1, 1))
        self.upsampler = nn.PixelShuffle(upscale)

    def forward(self, x):
        out = x
        for layer in self.body:
            out = layer(out)
        out = self.upsampler(out)
        return out + F.interpolate(x, scale_factor=self.upscale, mode="nearest")


def main():
    if len(sys.argv) != 3:
        sys.exit(__doc__)
    weights, out = sys.argv[1], sys.argv[2]
    state = torch.load(weights, map_location="cpu", weights_only=True)
    state = state.get("params_ema") or state.get("params") or state
    model = SRVGGNetCompact()
    model.load_state_dict(state, strict=True)
    model.eval()
    example = torch.rand(1, 3, 64, 64)
    torch.onnx.export(
        model,
        example,
        out,
        input_names=["image"],
        output_names=["upscaled"],
        dynamic_axes={"image": {2: "height", 3: "width"}, "upscaled": {2: "h4", 3: "w4"}},
        opset_version=17,
        dynamo=False,
    )
    print(f"wrote {out}")


if __name__ == "__main__":
    main()
