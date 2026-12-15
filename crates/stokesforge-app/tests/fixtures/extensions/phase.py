# Test bench of #618, not a product: a phase correction of two columns.
#
# The two columns are the real and imaginary parts of one signal. The phase
# turns the pair by an angle that grows along the points: phi(i) = phase0 +
# phase1 * i / (N - 1), in degrees. The result is the real part after the
# turn. Used by tests/extension_examples.rs and by the trial kit of #618.
import numpy as np
from stokesforge_extension import tool, ui, slider, Result

ui(
    title="Phase",
    inputs=[("re", "Real"), ("im", "Imaginary")],
    widgets=[
        slider("phase0", "Phase 0 (deg)", min=-180, max=180, default=0),
        slider("phase1", "Phase 1 (deg)", min=-360, max=360, default=0),
    ],
)


@tool
def phase(settings, re, im):
    n = len(re)
    ramp = np.arange(n) / max(n - 1, 1)
    angle = np.radians(settings["phase0"] + settings["phase1"] * ramp)
    phased = re * np.cos(angle) - im * np.sin(angle)
    return Result({"real_phased": phased}, notes=settings, replaces={"real_phased": "re"})
