"""Verify worker traces recorded by the single-core ArceOS experiment."""
from collections import Counter
from pathlib import Path
import re
import sys


def read_trace(path, name):
    text = path.read_text()
    if f"use {name} scheduler." not in text or "LAB PASS" not in text:
        raise ValueError(f"{path}: missing scheduler banner or completion")
    fields = dict(re.findall(r"LAB (\w+)=(\w+)", text))
    ticks, dispatch, slices = (fields[k] for k in ("ticks", "dispatch", "slices"))
    if Counter(ticks) != Counter(A=13, B=9, C=3) or len(dispatch) != len(slices):
        raise ValueError(f"{path}: incomplete trace")
    if name == "FIFO":
        valid = ticks == "A"*13 + "B"*9 + "C"*3 and dispatch == "ABC" and slices == "000"
    elif name == "Round-robin":
        valid = ticks.startswith("AABBCCAABB") and set(slices) == {"2"}
    else:
        valid = (ticks.startswith("AABBCCAABB") and "AAA" in ticks.rstrip("A")
                 and slices.startswith("222") and "3" in slices)
    if not valid:
        raise ValueError(f"{path}: unexpected scheduling pattern {fields}")
    print(f"{name:12}  {ticks}  {dispatch}  {slices}")


if __name__ == "__main__":
    directory = Path(sys.argv[1]) if len(sys.argv) > 1 else Path(__file__).parent / "logs"
    for policy, name in [("fifo", "FIFO"), ("rr", "Round-robin"), ("dynamic", "Dynamic RR")]:
        read_trace(directory / (policy + ".log"), name)
