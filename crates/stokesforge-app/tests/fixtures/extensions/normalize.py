# Test bench of #618, not a product: divide a curve by its largest absolute
# value, so that it peaks at 1 or -1. The button rescales the axes around the
# result. Used by tests/extension_examples.rs and by the trial kit of #618.
import numpy as np
from stokesforge_extension import tool, ui, button, Result

ui(
    title="Normalize",
    inputs=[("y", "Curve")],
    widgets=[button("normalize", "Normalize", rescale=True)],
)


@tool
def normalize(settings, y):
    peak = np.nanmax(np.abs(y)) if len(y) else 0.0
    if not np.isfinite(peak) or peak == 0.0:
        raise ValueError("the curve is zero everywhere: nothing to divide by")
    return Result({"y_normalized": y / peak}, replaces={"y_normalized": "y"})
