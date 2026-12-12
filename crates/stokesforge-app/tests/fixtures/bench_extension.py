# The extension of the latency bench of #617 (tests/extension_bench.rs): a
# slider that reshapes a curve of 64 k points with numpy.
import numpy as np
from stokesforge_extension import tool, ui, slider, Result

ui(
    title="Bench",
    inputs=[("y", "Curve")],
    widgets=[slider("gain", "Gain", min=0, max=100, default=1)],
)


@tool
def shape(settings, y):
    gain = settings["gain"]
    return Result({"y2": np.cos(y * 0.01 * gain) * (1.0 + gain)}, replaces={"y2": "y"})
