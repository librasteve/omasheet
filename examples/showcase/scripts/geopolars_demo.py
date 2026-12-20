# /// script
# requires-python = ">=3.11"
# dependencies = ["geopolars==0.1.0"]
# ///
"""omasheet -> GeoParquet -> GeoPolars -> GeoParquet -> omasheet.

Run from the repository: `uv run examples/showcase/scripts/geopolars_demo.py`.
"""

import os
import shutil
import subprocess
import tempfile
from pathlib import Path

# Polars reads and writes the GeoParquet `geo` key only where asked to.
os.environ["POLARS_GEOPARQUET_READ"] = "1"
os.environ["POLARS_GEOPARQUET_WRITE"] = "1.1"

import geopolars as gpl
import polars as pl

ROOT = Path(__file__).resolve().parents[3]
OMASHEET = os.environ.get("OMASHEET") or shutil.which("omasheet") or str(ROOT / "target/debug/omasheet")
WORK = Path(tempfile.mkdtemp(prefix="omasheet-geopolars-"))
EDINBURGH = (-3.1883, 55.9533)


def omasheet(*args):
    subprocess.run([OMASHEET, *args], check=True)


def step(title):
    print(f"\n== {title}", flush=True)


step("1. omasheet writes the Survey sheet as GeoParquet")
survey = WORK / "survey.parquet"
omasheet("export", str(ROOT / "examples/gps.omx"), "--parquet", "--sheet", "Survey", "-o", str(survey))

step("2. GeoPolars reads it: the points arrive native")
frame = pl.read_parquet(survey)
print(frame.schema)

step("3. GeoPolars: the hills over 900 m, by distance from Edinburgh")
hills = (
    frame.lazy()
    .filter(pl.col("Height") > 900)
    .with_columns(
        # Over the ellipsoid, in metres, the altitude left out.
        (
            gpl.distance("Where", gpl.point(pl.lit(EDINBURGH[0]), pl.lit(EDINBURGH[1]), crs="OGC:CRS84"), include_z=False)
            / 1000
        ).alias("FromEdinburgh")
    )
    .sort("FromEdinburgh")
    .collect()
)
print(hills)

step("4. GeoPolars writes GeoParquet, the points native")
result = WORK / "hills.parquet"
hills.write_parquet(result)

step("5. omasheet reads it back")
report = WORK / "hills.omx"
report.write_text(
    """view Hills := dataframe['hills.parquet']

Place         : String
Where         : GPS_PointXYZ
Height        : Float[.0f]
FromEdinburgh : Float[.1f]
"""
)
omasheet("print", str(report))
print(f"\nFiles are in {WORK}")
