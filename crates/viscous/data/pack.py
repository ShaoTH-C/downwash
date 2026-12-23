"""Packs NeuralFoil's xlarge network into network.bin: python pack.py path/to/neuralfoil/nn_weights_and_biases

u32 layer count, then rows and columns per layer, then per layer the weights column by column and the bias,
then the mean and the inverse covariance of the training inputs. Only the first six outputs are kept.
"""
import struct
import sys
from pathlib import Path

import numpy as np

src = Path(sys.argv[1])
net = np.load(src / "nn-xlarge.npz")
spread = np.load(src / "scaled_input_distribution.npz")
ids = sorted({int(k.split(".")[1]) for k in net})
layers = [(net[f"net.{i}.weight"], net[f"net.{i}.bias"]) for i in ids]
layers[-1] = (layers[-1][0][:6], layers[-1][1][:6])

with open(Path(__file__).with_name("network.bin"), "wb") as f:
    f.write(struct.pack("<I", len(layers)))
    for w, _ in layers:
        f.write(struct.pack("<II", *w.shape))
    for w, b in layers:
        f.write(w.astype("<f4").tobytes(order="F"))
        f.write(b.astype("<f4").tobytes())
    f.write(spread["mean_inputs_scaled"].astype("<f4").tobytes())
    f.write(spread["inv_cov_inputs_scaled"].astype("<f4").tobytes())
